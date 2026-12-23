//! Cache-backed wallet locks with ownership-aware nested calls.
use crate::{Error, database::ConnectionService};
use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
    thread::ThreadId,
    time::{Duration, Instant},
};

#[derive(Clone, Copy, Eq, PartialEq)]
enum Owner {
    Task(tokio::task::Id),
    // Tokio's block_on root is not a spawned task and stays on its calling thread.
    Root(ThreadId),
}
impl Owner {
    fn current() -> Self {
        CURRENT_OWNER.try_with(|owner| *owner).unwrap_or_else(|_| {
            tokio::task::try_id()
                .map_or_else(|| Self::Root(std::thread::current().id()), Self::Task)
        })
    }
}
tokio::task_local! { static CURRENT_OWNER: Owner; }

struct HeldLock {
    owner: Owner,
    lock: laravel::cache::Lock,
    expires: Instant,
}

pub struct LockService {
    connection: Arc<ConnectionService>,
    cache: laravel::cache::Repository,
    ttl: Duration,
    held: Arc<Mutex<HashMap<String, HeldLock>>>,
}
impl LockService {
    pub fn new(
        connection: Arc<ConnectionService>,
        cache: laravel::cache::Repository,
        ttl: Duration,
    ) -> Self {
        Self {
            connection,
            cache,
            ttl,
            held: Arc::default(),
        }
    }

    pub async fn block<T, F>(&self, key: &str, callback: F) -> Result<T, Error>
    where
        F: AsyncFnOnce() -> Result<T, Error>,
    {
        self.block_with_policy(key, callback, false).await
    }
    pub(crate) async fn wallet_block<T, F>(&self, key: &str, callback: F) -> Result<T, Error>
    where
        F: AsyncFnOnce() -> Result<T, Error>,
    {
        self.block_with_policy(key, callback, true).await
    }
    async fn block_with_policy<T, F>(
        &self,
        key: &str,
        callback: F,
        release_at_boundary: bool,
    ) -> Result<T, Error>
    where
        F: AsyncFnOnce() -> Result<T, Error>,
    {
        let owner = Owner::current();
        if self.is_blocked(key) {
            return callback().await;
        }
        let name = format!("wallet_lock::{key}");
        let lock = if self.ttl.is_zero() {
            self.cache.lock_until_release(&name)
        } else {
            self.cache.lock(&name, self.ttl)
        };
        if self.connection.get().in_transaction() {
            lock.block(self.ttl)
                .await
                .map_err(Error::from_framework_transport)?;
            self.remember(key, owner, lock.clone());
            if !release_at_boundary {
                return CURRENT_OWNER.scope(owner, callback()).await;
            }
            let release = TransactionLease {
                held: self.held.clone(),
                key: key.to_owned(),
                lock: Some(lock),
            };
            let result = CURRENT_OWNER.scope(owner, callback()).await;
            self.connection
                .get()
                .after_commit(move || async move { release.finish().await })
                .await
                .map_err(Error::from_framework_transport)?;
            return result;
        }
        lock.block(self.ttl)
            .get(|| async {
                self.remember(key, owner, lock.clone());
                let _marker = HeldMarker {
                    held: &self.held,
                    key,
                    token: lock.owner(),
                };
                // The framework releases this backend lock on success, error, panic or cancellation.
                // Nesting keeps the owner's identity; separately spawned tasks do not inherit it.
                Ok(CURRENT_OWNER.scope(owner, callback()).await)
            })
            .await
            .map_err(Error::from_framework_transport)?
    }

    pub fn is_blocked(&self, key: &str) -> bool {
        if self.ttl.is_zero() {
            return false;
        }
        let owner = Owner::current();
        let mut held = self.held.lock().expect("wallet lock state is not poisoned");
        if held
            .get(key)
            .is_some_and(|entry| entry.expires <= Instant::now())
        {
            held.remove(key);
        }
        held.get(key).is_some_and(|entry| entry.owner == owner)
    }

    pub async fn releases(&self, keys: &[&str]) -> Result<(), Error> {
        let owner = Owner::current();
        for key in keys {
            let lock = {
                let held = self.held.lock().expect("wallet lock state is not poisoned");
                held.get(*key)
                    .filter(|entry| entry.owner == owner)
                    .map(|entry| entry.lock.clone())
            };
            if let Some(lock) = lock {
                // Owner-checked release cannot remove a different task's renewed backend lease.
                lock.release()
                    .await
                    .map_err(Error::from_framework_transport)?;
                forget(&self.held, key, lock.owner());
            }
        }
        Ok(())
    }

    pub(crate) fn capture_lease(&self, key: &str) -> Option<TransactionLease> {
        let owner = Owner::current();
        let held = self.held.lock().expect("wallet lock state is not poisoned");
        let entry = held.get(key).filter(|entry| entry.owner == owner)?;
        Some(TransactionLease {
            held: self.held.clone(),
            key: key.to_owned(),
            lock: Some(entry.lock.clone()),
        })
    }

    fn remember(&self, key: &str, owner: Owner, lock: laravel::cache::Lock) {
        self.held
            .lock()
            .expect("wallet lock state is not poisoned")
            .insert(
                key.to_owned(),
                HeldLock {
                    owner,
                    lock,
                    expires: Instant::now() + self.ttl,
                },
            );
    }
}

struct HeldMarker<'a> {
    held: &'a Mutex<HashMap<String, HeldLock>>,
    key: &'a str,
    token: &'a str,
}
impl Drop for HeldMarker<'_> {
    fn drop(&mut self) {
        forget(self.held, self.key, self.token);
    }
}
fn forget(held: &Mutex<HashMap<String, HeldLock>>, key: &str, token: &str) {
    let mut held = held.lock().expect("wallet lock state is not poisoned");
    if held
        .get(key)
        .is_some_and(|entry| entry.lock.owner() == token)
    {
        held.remove(key);
    }
}

// The native database discards callbacks on rollback. Keep the exact owner token in that
// discarded callback so cleanup cannot release a different owner's renewed lease.
pub(crate) struct TransactionLease {
    held: Arc<Mutex<HashMap<String, HeldLock>>>,
    key: String,
    lock: Option<laravel::cache::Lock>,
}
impl TransactionLease {
    pub(crate) async fn finish(mut self) -> laravel::Result<()> {
        if let Some(lock) = self.lock.as_ref() {
            lock.release().await?;
            forget(&self.held, &self.key, lock.owner());
        }
        self.lock = None;
        Ok(())
    }
}
impl Drop for TransactionLease {
    fn drop(&mut self) {
        if let Some(lock) = self.lock.take() {
            forget(&self.held, &self.key, lock.owner());
            let _ = laravel::task::background(async move { lock.release().await.map(drop) });
        }
    }
}
