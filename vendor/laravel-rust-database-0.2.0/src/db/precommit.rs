//! Transaction-owned, keyed work executed on the caller before the root SQL commit.
use crate::{Error, Result};
use futures_util::future::BoxFuture;
use std::sync::{
    Arc, Mutex, PoisonError,
    atomic::{AtomicBool, AtomicU64, Ordering},
};

/// Opaque process-local root transaction identity and its actual SQL commit outcome.
/// Savepoints share this handle. False means SQL has not committed; it does not
/// distinguish a pending transaction from an aborted one.
#[derive(Clone, Debug)]
pub struct TransactionScope {
    id: u64,
    committed: Arc<AtomicBool>,
}
impl TransactionScope {
    /// Stable root identity for this process; not a database key or nesting depth.
    #[must_use]
    pub fn id(&self) -> u64 {
        self.id
    }
    /// True only after the root SQL commit succeeded, even if later callbacks fail.
    #[must_use]
    pub fn is_committed(&self) -> bool {
        self.committed.load(Ordering::Acquire)
    }
}

type Callback = Box<dyn FnOnce() -> BoxFuture<'static, Result<()>> + Send>;
struct Entry {
    key: usize,
    token: u64,
    callback: Callback,
}
#[derive(Default)]
struct State {
    flushing: bool,
    entries: Vec<Entry>,
}
static NEXT_SCOPE: AtomicU64 = AtomicU64::new(1);
pub(super) struct Work {
    scope: TransactionScope,
    state: Mutex<State>,
    sequence: AtomicU64,
}
impl Default for Work {
    fn default() -> Self {
        Self {
            scope: TransactionScope {
                id: NEXT_SCOPE.fetch_add(1, Ordering::Relaxed),
                committed: Arc::default(),
            },
            state: Mutex::default(),
            sequence: AtomicU64::default(),
        }
    }
}
pub(super) struct Registration {
    work: Arc<Work>,
    token: u64,
}
impl Drop for Registration {
    fn drop(&mut self) {
        self.work
            .state
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .entries
            .retain(|entry| entry.token != self.token);
    }
}
impl Work {
    pub(super) fn scope(&self) -> TransactionScope {
        self.scope.clone()
    }
    pub(super) fn committed(&self) {
        self.scope.committed.store(true, Ordering::Release);
    }
    pub(super) fn register<F, Fut>(
        self: &Arc<Self>,
        key: usize,
        callback: F,
    ) -> Result<Option<Registration>>
    where
        F: FnOnce() -> Fut + Send + 'static,
        Fut: Future<Output = Result<()>> + Send + 'static,
    {
        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        if state.flushing {
            return Err(Error::msg(
                "can't register before-commit work while root commit work is running",
            ));
        }
        if state.entries.iter().any(|entry| entry.key == key) {
            return Ok(None);
        }
        let token = self.sequence.fetch_add(1, Ordering::Relaxed);
        state.entries.push(Entry {
            key,
            token,
            callback: Box::new(move || Box::pin(callback())),
        });
        Ok(Some(Registration {
            work: self.clone(),
            token,
        }))
    }
    pub(super) async fn flush(&self) -> Result<()> {
        let entries = {
            let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
            state.flushing = true;
            std::mem::take(&mut state.entries)
        };
        for entry in entries {
            (entry.callback)().await?;
        }
        Ok(())
    }
}
