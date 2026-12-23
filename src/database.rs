//! Source result/count/control policy with selected native task/connection nesting.
use crate::{Error, ErrorKind, ErrorOrigin};
use laravel::db::AnyConnection;
use std::{
    future::Future,
    pin::Pin,
    sync::{
        Arc, Mutex,
        atomic::{AtomicU64, Ordering},
    },
};

type CommitWork =
    Box<dyn FnOnce() -> Pin<Box<dyn Future<Output = Result<(), Error>> + Send>> + Send>;
tokio::task_local! { static OWNED_COMMIT: Arc<CommitScope>; }
static COMMIT_SEQUENCE: AtomicU64 = AtomicU64::new(1);
struct CommitScope {
    id: u64,
    rollback: Mutex<Vec<CommitWork>>,
    restoration: tokio::sync::Mutex<Option<Result<(), Error>>>,
    committed: std::sync::OnceLock<Arc<dyn Fn() -> bool + Send + Sync>>,
}
impl CommitScope {
    fn was_committed(&self) -> bool {
        self.committed.get().is_some_and(|committed| committed())
    }
    async fn restore(&self) -> Result<(), Error> {
        let mut restored = self.restoration.lock().await;
        if let Some(result) = &*restored {
            return result.clone();
        }
        if self.was_committed() {
            return Ok(());
        }
        let work = std::mem::take(&mut *self.rollback.lock().expect("rollback work lock"));
        let mut failure = None;
        for callback in work.into_iter().rev() {
            if let Err(error) = callback().await {
                failure.get_or_insert(error);
            }
        }
        let result = failure.map_or(Ok(()), Err);
        *restored = Some(result.clone());
        result
    }
}
// This guard belongs to the native callback frame, rather than the waiting caller.
// The SDK may finish a root commit in its own task after that caller is cancelled.
struct CommitCompletion(Arc<CommitScope>);
impl Drop for CommitCompletion {
    fn drop(&mut self) {
        if !self.0.was_committed()
            && !self
                .0
                .rollback
                .lock()
                .expect("rollback work lock")
                .is_empty()
        {
            let scope = self.0.clone();
            let _ =
                laravel::task::background(async move { scope.restore().await.map_err(Into::into) });
        }
    }
}
pub(crate) fn commit_scope_id() -> Option<u64> {
    OWNED_COMMIT.try_with(|scope| scope.id).ok()
}
pub(crate) fn on_rollback(callback: CommitWork) {
    let _ = OWNED_COMMIT.try_with(|scope| {
        scope
            .rollback
            .lock()
            .expect("rollback work lock")
            .push(callback)
    });
}

mod value;
pub use value::{
    CountedValue, OrdinaryValue, Rollback, SourceCountable, TransactionFailure, TransactionValue,
    ValueDecision,
};

/// Captured native connection: selection occurs when the lazy factory first constructs it.
pub struct ConnectionService {
    connection: AnyConnection,
}
impl ConnectionService {
    pub fn new(connection: AnyConnection) -> Self {
        Self { connection }
    }
    pub fn get(&self) -> &AnyConnection {
        &self.connection
    }
}

/// Typed counterpart of the source database-policy interface singleton.
/// Concrete auto-resolution lifetime and arbitrary replacement policies remain separate mappings.
pub struct DatabaseService {
    connection: Arc<ConnectionService>,
    beginning: std::sync::OnceLock<Arc<dyn Fn() + Send + Sync>>,
}
impl DatabaseService {
    pub fn new(connection: Arc<ConnectionService>) -> Self {
        Self {
            connection,
            beginning: std::sync::OnceLock::new(),
        }
    }
    pub(crate) fn check_wallet_connection(
        &self,
        wallet: &crate::models::Wallet,
    ) -> Result<(), Error> {
        if crate::persistence::wallet_route(wallet)?.connection.name()
            != self.connection.get().name()
        {
            return Err(Error::connection_mismatch());
        }
        Ok(())
    }
    pub(crate) fn on_beginning(&self, callback: Arc<dyn Fn() + Send + Sync>) {
        let _ = self.beginning.set(callback);
    }
    pub async fn transaction<T, F>(&self, callback: F) -> Result<T, Error>
    where
        T: TransactionValue,
        F: AsyncFnOnce() -> Result<T, Error>,
    {
        self.transaction_controlled(async || callback().await.map_err(TransactionFailure::Thrown))
            .await
    }
    pub async fn transaction_controlled<T, F>(&self, callback: F) -> Result<T, Error>
    where
        T: TransactionValue,
        F: AsyncFnOnce() -> Result<T, TransactionFailure<T>>,
    {
        self.transaction_observed(callback, &mut false).await
    }
    // Report only the outcome of a root this call owns. A nested successful
    // callback, or a false/empty result returned after rollback, is not a commit.
    pub(crate) async fn transaction_observed<T, F>(
        &self,
        callback: F,
        acknowledged: &mut bool,
    ) -> Result<T, Error>
    where
        T: TransactionValue,
        F: AsyncFnOnce() -> Result<T, TransactionFailure<T>>,
    {
        *acknowledged = false;
        if self.connection.get().in_transaction() {
            return match callback().await {
                Ok(value) => Ok(value),
                Err(TransactionFailure::Thrown(error)) => Err(wrap_runtime(error)),
                Err(TransactionFailure::Rollback(payload)) => Ok(payload.into_result()),
            };
        }
        if let Some(beginning) = self.beginning.get() {
            beginning();
        }
        let scope = Arc::new(());
        let callback_scope = scope.clone();
        let mut result_slot = None;
        let output = &mut result_slot;
        let commit = Arc::new(CommitScope {
            id: COMMIT_SEQUENCE.fetch_add(1, Ordering::Relaxed),
            rollback: Mutex::default(),
            restoration: tokio::sync::Mutex::default(),
            committed: std::sync::OnceLock::new(),
        });
        let connection = self.connection.get().clone();
        let transaction: laravel::Result<()> = OWNED_COMMIT
            .scope(
                commit.clone(),
                self.connection.get().transaction(async move |_tx| {
                    let completion = CommitCompletion(OWNED_COMMIT.with(Arc::clone));
                    let native = connection.transaction_scope().ok_or_else(|| {
                        laravel::Error::msg("native transaction scope is missing")
                    })?;
                    let _ = completion
                        .0
                        .committed
                        .set(Arc::new(move || native.is_committed()));
                    connection
                        .after_commit(move || async move {
                            drop(completion);
                            Ok(())
                        })
                        .await?;
                    let (value, rollback) = match callback().await {
                        Ok(value) => {
                            let inspected = value.inspect_value().await;
                            match inspected {
                                Ok(decision) => (
                                    value,
                                    matches!(
                                        decision,
                                        ValueDecision::Boolean(false) | ValueDecision::Counted(0)
                                    ),
                                ),
                                Err(TransactionFailure::Thrown(error)) => return Err(error.into()),
                                Err(TransactionFailure::Rollback(payload)) => {
                                    (payload.into_result(), true)
                                }
                            }
                        }
                        Err(TransactionFailure::Thrown(error)) => return Err(error.into()),
                        Err(TransactionFailure::Rollback(payload)) => (payload.into_result(), true),
                    };
                    *output = Some(value);
                    if rollback {
                        Err(ResultRollback {
                            scope: callback_scope,
                        }
                        .into())
                    } else {
                        Ok(())
                    }
                }),
            )
            .await;
        *acknowledged = commit.was_committed();
        if transaction.is_err() {
            commit.restore().await?;
        }
        match transaction {
            Ok(()) => take_result(result_slot),
            Err(error)
                if error
                    .downcast_ref::<ResultRollback>()
                    .is_some_and(|signal| Arc::ptr_eq(&signal.scope, &scope)) =>
            {
                take_result(result_slot)
            }
            Err(error) => {
                let error = wrap_runtime(Error::from_framework_transport(error));
                Err(if *acknowledged {
                    error.after_sql_commit()
                } else {
                    error
                })
            }
        }
    }
}

fn wrap_runtime(error: Error) -> Error {
    if error.origin() != ErrorOrigin::Package && error.kind() != ErrorKind::RecordsNotFound {
        Error::from_parts(
            ErrorKind::TransactionFailed,
            format!("Transaction failed. Message: {}", error.message()),
            "1024",
            ErrorOrigin::Package,
            Some(error),
        )
    } else {
        error
    }
}

#[derive(Debug)]
struct ResultRollback {
    scope: Arc<()>,
}
impl std::fmt::Display for ResultRollback {
    fn fmt(&self, _formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        Ok(())
    }
}
impl std::error::Error for ResultRollback {}

fn take_result<T>(slot: Option<T>) -> Result<T, Error> {
    slot.ok_or_else(|| {
        Error::from_parts(
            ErrorKind::External,
            "Transaction result slot was not written.",
            "0",
            ErrorOrigin::Infrastructure,
            None,
        )
    })
}

pub(crate) fn refund_rollback(scope: Arc<()>) -> laravel::Error {
    ResultRollback { scope }.into()
}

pub(crate) fn is_refund_rollback(error: &laravel::Error, scope: &Arc<()>) -> bool {
    error
        .downcast_ref::<ResultRollback>()
        .is_some_and(|signal| Arc::ptr_eq(&signal.scope, scope))
}
