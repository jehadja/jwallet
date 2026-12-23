//! Task-owned lazy balance forks used by atomic wallet operations.
use crate::Error;
use std::{
    collections::HashMap,
    future::Future,
    pin::Pin,
    sync::{
        Arc, Mutex,
        atomic::{AtomicU64, Ordering},
    },
    thread::ThreadId,
};
type Values = Vec<(String, String)>;
/// A single-use, lazy fetch of exact balances for the selected wallets.
pub type BalanceLoader =
    Box<dyn FnOnce() -> Pin<Box<dyn Future<Output = Result<Values, Error>> + Send>> + Send>;

/// The owner of an atomic operation's overlay. Implementations must also
/// release remaining entries on Drop, including on cancellation or panic.
pub trait BalanceLease: Send + Sync {
    fn release(&self, key: &str) -> Result<(), Error>;
}

/// Replaceable balance state shared by atomic operations and storage reads.
#[async_trait::async_trait]
pub trait BalanceState: Send + Sync {
    fn fork(&self, keys: &[String], load: BalanceLoader) -> Result<Box<dyn BalanceLease>, Error>;

    async fn get(&self, key: &str) -> Result<Option<String>, Error>;

    /// Called after the lock boundary even when acquisition or fork failed.
    /// Only release values owned by this operation, never a replacement fork.
    fn drop_key(&self, key: &str, lease: Option<&dyn BalanceLease>) -> Result<(), Error> {
        match lease {
            Some(lease) => lease.release(key),
            None => Ok(()),
        }
    }
}

#[derive(Clone, Copy, Eq, PartialEq, Hash)]
enum Scope {
    Task(tokio::task::Id),
    Root(ThreadId),
}
impl Scope {
    fn current() -> Self {
        tokio::task::try_id().map_or_else(|| Self::Root(std::thread::current().id()), Self::Task)
    }
}
type Key = (Scope, String);
#[derive(Default)]
struct Entries {
    slots: HashMap<Key, (u64, Option<String>)>,
    callbacks: HashMap<u64, BalanceLoader>,
    members: HashMap<u64, indexmap::IndexSet<String>>,
}
#[derive(Default)]
struct State {
    entries: Mutex<Entries>,
    sequence: AtomicU64,
}
#[derive(Default)]
pub struct StateService {
    state: Arc<State>,
}
/// Retaining this guard owns the lifetime of a lazily loaded balance group.
/// Its cleanup cannot discard a newer fork for the same key.
#[must_use]
pub struct ForkScope {
    state: Arc<State>,
    scope: Scope,
    id: u64,
}
impl StateService {
    pub fn new() -> Self {
        Self::default()
    }
    /// Register one lazy loader for a group; no callback runs until its first read.
    pub fn fork<F, Fut>(&self, keys: Vec<String>, callback: F) -> ForkScope
    where
        F: FnOnce() -> Fut + Send + 'static,
        Fut: Future<Output = Result<Values, Error>> + Send + 'static,
    {
        self.register(keys, Box::new(move || Box::pin(callback())))
    }

    fn register(&self, keys: Vec<String>, load: BalanceLoader) -> ForkScope {
        let scope = Scope::current();
        let id = self.state.sequence.fetch_add(1, Ordering::Relaxed);
        let mut entries = self.state.entries.lock().expect("balance state lock");
        for key in &keys {
            entries.slots.insert((scope, key.clone()), (id, None));
        }
        if !keys.is_empty() {
            entries.callbacks.insert(id, load);
            entries.members.insert(id, keys.into_iter().collect());
        }
        ForkScope {
            state: self.state.clone(),
            scope,
            id,
        }
    }
    pub async fn get(&self, key: &str) -> Result<Option<String>, Error> {
        let scope = Scope::current();
        let scoped = (scope, key.to_owned());
        let (id, callback) = {
            let mut entries = self.state.entries.lock().expect("balance state lock");
            let Some((id, value)) = entries.slots.get(&scoped) else {
                return Ok(None);
            };
            if value.is_some() {
                return Ok(value.clone());
            }
            let id = *id;
            // Drain before awaiting: the loader may call Bookkeeper and recursively
            // consult this overlay for any member of the same balance group.
            let Some(callback) = entries.callbacks.remove(&id) else {
                return Ok(None);
            };
            (id, callback)
        };
        let values = callback().await?;
        let mut entries = self.state.entries.lock().expect("balance state lock");
        // Keep the owner ID even while the loader awaits. A replaced or cancelled
        // reader must never publish a stale balance, including via a sibling key.
        if entries
            .slots
            .get(&scoped)
            .is_none_or(|(owner, _)| *owner != id)
        {
            return Err(Error::runtime("Balance fork expired during loading"));
        }
        let Entries { slots, members, .. } = &mut *entries;
        let keys = members.get_mut(&id).expect("registered balance fork");
        for (name, value) in values {
            let slot = (scope, name);
            match slots.get_mut(&slot) {
                Some((owner, current)) if *owner == id => *current = Some(value),
                // The source also exposes extra results. Retain them only while
                // the lease lives, without resurrecting explicitly dropped keys.
                None if keys.insert(slot.1.clone()) => {
                    slots.insert(slot, (id, Some(value)));
                }
                _ => {}
            }
        }
        Ok(slots.get(&scoped).and_then(|(_, value)| value.clone()))
    }
    pub fn drop_key(&self, key: &str) {
        self.state.drop_key(Scope::current(), key, None);
    }
}

#[async_trait::async_trait]
impl BalanceState for StateService {
    fn fork(&self, keys: &[String], load: BalanceLoader) -> Result<Box<dyn BalanceLease>, Error> {
        Ok(Box::new(self.register(keys.to_vec(), load)))
    }

    async fn get(&self, key: &str) -> Result<Option<String>, Error> {
        StateService::get(self, key).await
    }
}

impl State {
    fn drop_key(&self, scope: Scope, key: &str, owner: Option<u64>) {
        let scoped = (scope, key.to_owned());
        let mut entries = self.entries.lock().expect("balance state lock");
        if let Some(&(id, _)) = entries.slots.get(&scoped)
            && owner.is_none_or(|owner| owner == id)
        {
            entries.slots.remove(&scoped);
            // Loader captures may own other guards. Release them outside the mutex.
            let callback = entries.callbacks.remove(&id);
            drop(entries);
            drop(callback);
        }
    }
}
impl Drop for ForkScope {
    fn drop(&mut self) {
        let mut entries = self.state.entries.lock().expect("balance state lock");
        let callback = entries.callbacks.remove(&self.id);
        if let Some(keys) = entries.members.remove(&self.id) {
            for key in keys {
                let scoped = (self.scope, key);
                if entries
                    .slots
                    .get(&scoped)
                    .is_some_and(|(id, _)| *id == self.id)
                {
                    entries.slots.remove(&scoped);
                }
            }
        }
        drop(entries);
        drop(callback);
    }
}

impl BalanceLease for ForkScope {
    fn release(&self, key: &str) -> Result<(), Error> {
        self.state.drop_key(self.scope, key, Some(self.id));
        Ok(())
    }
}
