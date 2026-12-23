//! Typed wallet events with transaction-owned buffering and ordered dispatch.
use crate::{models::TransactionType, state::WalletKey};
use laravel::event::Event;
mod assembler;
pub use assembler::{
    AssembledEvent, BalanceUpdatedEventAssembler, DefaultEventAssembler,
    TransactionCreatedEventAssembler, WalletCreatedEventAssembler,
};

#[derive(Event)]
#[event(at_dispatch)]
pub struct BalanceUpdatedEvent {
    pub wallet_id: i64,
    pub wallet_uuid: String,
    pub balance: String,
    pub updated_at: laravel::time::ZonedDateTime,
}
#[derive(Event)]
#[event(at_dispatch)]
pub struct TransactionCreatedEvent {
    pub id: i64,
    pub wallet_id: i64,
    pub transaction_type: TransactionType,
    pub created_at: laravel::time::ZonedDateTime,
}
#[derive(Event)]
#[event(at_dispatch)]
pub struct WalletCreatedEvent {
    pub holder_type: String,
    pub holder_id: WalletKey,
    pub wallet_id: i64,
    pub wallet_uuid: String,
    pub created_at: laravel::time::ZonedDateTime,
}

use crate::{
    Error,
    models::{Transaction, Wallet},
};
use std::{
    collections::{HashMap, HashSet},
    sync::{
        Arc, Mutex,
        atomic::{AtomicU64, Ordering},
    },
    thread::ThreadId,
};
#[derive(Clone, Copy, Eq, PartialEq, Hash)]
enum Scope {
    Native(u64),
    Task(tokio::task::Id),
    Root(ThreadId),
}
impl Scope {
    fn connection(connection: &laravel::db::AnyConnection) -> Self {
        connection
            .transaction_scope()
            .map_or_else(Self::current, |scope| Self::Native(scope.id()))
    }
    fn current() -> Self {
        tokio::task::try_id().map_or_else(|| Self::Root(std::thread::current().id()), Self::Task)
    }
}
enum QueuedEvent {
    Ready(AssembledEvent),
    Balance(
        Arc<Wallet>,
        String,
        Arc<Mutex<BalanceCommit>>,
        crate::regulator::RegulatorService,
    ),
}
#[derive(Clone, Default)]
pub(crate) enum BalanceCommit {
    #[default]
    Pending,
    Absent,
    Updated {
        balance: String,
        ordinal: usize,
    },
}
#[derive(Default)]
struct Queue {
    entries: Mutex<HashMap<Scope, Vec<(u64, QueuedEvent)>>>,
    sequence: AtomicU64,
    scheduled: Mutex<HashSet<Scope>>,
    owners: Mutex<HashMap<Scope, Scope>>,
    completed: Mutex<HashSet<Scope>>,
}
/// Transaction-owned event buffering. Dropped callbacks discard their own entries on rollback.
#[derive(Default)]
pub struct DispatcherService {
    queue: Arc<Queue>,
}
struct PendingScope {
    context: DispatchContext,
    keep_ready: bool,
}

// The SQL root owns the flush, but each additional event belongs to the
// savepoint that pushed it. The SDK drops that frame's callbacks on rollback.
struct PendingEntry {
    queue: Arc<Queue>,
    scope: Scope,
    token: Option<u64>,
}
impl PendingEntry {
    fn retain(mut self) {
        self.token = None;
    }
}
impl Drop for PendingEntry {
    fn drop(&mut self) {
        if let Some(token) = self.token {
            self.queue.remove_token(self.scope, token);
        }
    }
}
impl Drop for PendingScope {
    fn drop(&mut self) {
        self.context
            .queue
            .scheduled
            .lock()
            .expect("event schedule lock")
            .remove(&self.context.scope);
        if !self.keep_ready {
            self.context.queue.clear_scope(self.context.scope);
        } else {
            self.context.queue.prune(self.context.scope);
        }
    }
}
impl DispatcherService {
    async fn policy() -> Result<Arc<dyn BufferedEventDispatcher>, Error> {
        laravel::resolve::<dyn BufferedEventDispatcher>()
            .await
            .map(Into::into)
            .map_err(Error::from_framework_transport)
    }
    fn context_on(&self, connection: laravel::db::AnyConnection) -> DispatchContext {
        DispatchContext {
            queue: self.queue.clone(),
            scope: Scope::connection(&connection),
            owner: Scope::current(),
            connection,
            token: None,
        }
    }
    async fn dispatch_on(
        &self,
        event: AssembledEvent,
        connection: laravel::db::AnyConnection,
    ) -> Result<DispatchContext, Error> {
        let mut context = self.context_on(connection);
        let token = self.queue.sequence.fetch_add(1, Ordering::Relaxed);
        context.token = Some(token);
        let policy = Self::policy().await?;
        if let Err(error) = policy.dispatch(&context, event).await {
            self.queue.remove_token(context.scope, token);
            return Err(error);
        }
        if context.in_transaction() {
            self.schedule(&context, policy).await?;
        }
        Ok(context)
    }
    async fn schedule(
        &self,
        context: &DispatchContext,
        policy: Arc<dyn BufferedEventDispatcher>,
    ) -> Result<(), Error> {
        if !self
            .queue
            .scheduled
            .lock()
            .expect("event schedule lock")
            .insert(context.scope)
        {
            let entry = PendingEntry {
                queue: self.queue.clone(),
                scope: context.scope,
                token: context.token,
            };
            return context
                .connection
                .after_commit(move || async move {
                    entry.retain();
                    Ok(())
                })
                .await
                .map_err(Error::from_framework_transport);
        }
        let mut committed = context.clone();
        committed.token = None;
        let mut guard = PendingScope {
            context: committed,
            keep_ready: false,
        };
        context
            .connection
            .after_commit(move || async move {
                guard
                    .context
                    .queue
                    .completed
                    .lock()
                    .expect("event completion lock")
                    .insert(guard.context.scope);
                let scope = guard.context.scope;
                let (balances, regulator) = guard.context.queue.take_balances(scope);
                let assembled =
                    Queue::assemble_balances(scope, balances, &guard.context, policy.as_ref())
                        .await;
                // Source committed: flush in finally; a flush error skips selected forgot.
                let result = async {
                    policy.flush(&guard.context).await?;
                    let purge = match (scope, regulator) {
                        (Scope::Native(id), Some(regulator)) => regulator.purge_native(id).await,
                        _ => Ok(()),
                    };
                    policy.forgot(&guard.context).await?;
                    purge?;
                    assembled
                }
                .await;
                guard.keep_ready = result.is_ok();
                drop(guard);
                result.map_err(|error| DispatchFailure(error).into())
            })
            .await
            .map_err(Error::from_framework_transport)
    }
    pub(crate) async fn wallet_created(&self, wallet: &Wallet) -> Result<(), Error> {
        let event = laravel::resolve::<dyn WalletCreatedEventAssembler>()
            .await
            .map_err(Error::from_framework_transport)?
            .create(wallet)?;
        let context = self
            .dispatch_on(event, crate::persistence::wallet_route(wallet)?.connection)
            .await?;
        Self::policy().await?.lazy_flush(&context).await
    }
    // A reinsert reconciles the old projection directly against the surviving
    // ledger. Enqueue that change without adding another financial delta.
    pub(crate) async fn restored_balance(&self, wallet: &Wallet) -> Result<(), Error> {
        let event = laravel::resolve::<dyn BalanceUpdatedEventAssembler>()
            .await
            .map_err(Error::from_framework_transport)?
            .create(wallet)?;
        self.dispatch_on(event, crate::persistence::wallet_route(wallet)?.connection)
            .await?;
        Ok(())
    }
    pub(crate) async fn transaction_created(&self, transaction: &Transaction) -> Result<(), Error> {
        let event = laravel::resolve::<dyn TransactionCreatedEventAssembler>()
            .await
            .map_err(Error::from_framework_transport)?
            .create(transaction)?;
        let context = self
            .dispatch_on(
                event,
                crate::persistence::transaction_route(transaction)?.connection,
            )
            .await?;
        if !context.in_transaction() {
            Self::policy().await?.lazy_flush(&context).await?;
        }
        Ok(())
    }
    pub(crate) async fn balance_changed(
        &self,
        wallet: &Wallet,
        delta: String,
        committed_balance: Arc<Mutex<BalanceCommit>>,
        regulator: crate::regulator::RegulatorService,
    ) -> Result<(), Error> {
        let policy = Self::policy().await?;
        let mut context = self.context_on(crate::persistence::wallet_route(wallet)?.connection);
        self.queue.remember(&context);
        let id = self.queue.sequence.fetch_add(1, Ordering::Relaxed);
        context.token = Some(id);
        self.queue
            .entries
            .lock()
            .expect("event queue lock")
            .entry(context.scope)
            .or_default()
            .push((
                id,
                QueuedEvent::Balance(
                    Arc::new(wallet.shared_handle()),
                    delta,
                    committed_balance,
                    regulator,
                ),
            ));
        self.schedule(&context, policy).await
    }
}
type EventGroups = indexmap::IndexMap<std::any::TypeId, Vec<AssembledEvent>>;
type BalanceCandidates =
    indexmap::IndexMap<String, (Arc<Wallet>, Vec<String>, Arc<Mutex<BalanceCommit>>)>;
impl Queue {
    fn remember(&self, context: &DispatchContext) {
        self.owners
            .lock()
            .expect("event owner lock")
            .insert(context.scope, context.owner);
    }
    fn scopes(&self, context: &DispatchContext) -> HashSet<Scope> {
        // Explicit/manual work from this caller remains visible when the caller
        // enters a native transaction. Other live transaction scopes stay owned.
        let mut scopes = HashSet::from([context.scope, context.owner]);
        let completed = self
            .completed
            .lock()
            .expect("event completion lock")
            .clone();
        for (scope, owner) in self.owners.lock().expect("event owner lock").iter() {
            if *owner == context.owner && completed.contains(scope) {
                scopes.insert(*scope);
            }
        }
        scopes
    }
    fn prune(&self, scope: Scope) {
        let pending = self
            .entries
            .lock()
            .expect("event queue lock")
            .contains_key(&scope);
        let scheduled = self
            .scheduled
            .lock()
            .expect("event schedule lock")
            .contains(&scope);
        if !pending && !scheduled {
            self.owners.lock().expect("event owner lock").remove(&scope);
            self.completed
                .lock()
                .expect("event completion lock")
                .remove(&scope);
        }
    }
    fn clear_scope(&self, scope: Scope) {
        self.entries
            .lock()
            .expect("event queue lock")
            .remove(&scope);
        self.owners.lock().expect("event owner lock").remove(&scope);
        self.completed
            .lock()
            .expect("event completion lock")
            .remove(&scope);
    }
    fn remove_token(&self, scope: Scope, token: u64) {
        let mut entries = self.entries.lock().expect("event queue lock");
        if let Some(events) = entries.get_mut(&scope) {
            events.retain(|(id, _)| *id != token);
            if events.is_empty() {
                entries.remove(&scope);
            }
        }
        drop(entries);
        self.prune(scope);
    }
    fn take_ready(&self, context: &DispatchContext) -> Vec<(u64, AssembledEvent)> {
        let scopes = self.scopes(context);
        let mut ready = Vec::new();
        let mut entries = self.entries.lock().expect("event queue lock");
        for scope in &scopes {
            if let Some(events) = entries.remove(scope) {
                let mut deferred = Vec::new();
                for (id, event) in events {
                    match event {
                        QueuedEvent::Ready(event) => ready.push((id, event)),
                        other => deferred.push((id, other)),
                    }
                }
                if !deferred.is_empty() {
                    entries.insert(*scope, deferred);
                }
            }
        }
        drop(entries);
        for scope in scopes {
            self.prune(scope);
        }
        ready.sort_by_key(|(id, _)| *id);
        ready
    }
    async fn flush_ready(&self, context: &DispatchContext) -> Result<(), Error> {
        let mut groups = EventGroups::new();
        for (_, event) in self.take_ready(context) {
            groups.entry(event.id).or_default().push(event);
        }
        for (_, events) in groups {
            for event in events {
                event.dispatch().await?;
            }
        }
        Ok(())
    }
    fn take_balances(
        &self,
        scope: Scope,
    ) -> (
        BalanceCandidates,
        Option<crate::regulator::RegulatorService>,
    ) {
        let mut balances = BalanceCandidates::new();
        let mut regulator = None;
        let mut entries = self.entries.lock().expect("event queue lock");
        if let Some(events) = entries.remove(&scope) {
            let mut ready = Vec::new();
            for (id, event) in events {
                match event {
                    QueuedEvent::Balance(wallet, delta, receipt, owner) => {
                        regulator.get_or_insert(owner);
                        balances
                            .entry(wallet.uuid())
                            .or_insert_with(|| (wallet, Vec::new(), receipt))
                            .1
                            .push(delta);
                    }
                    event => ready.push((id, event)),
                }
            }
            if !ready.is_empty() {
                entries.insert(scope, ready);
            }
        }
        drop(entries);
        (balances, regulator)
    }
    async fn assemble_balances(
        scope: Scope,
        balances: BalanceCandidates,
        context: &DispatchContext,
        policy: &dyn BufferedEventDispatcher,
    ) -> Result<(), Error> {
        if balances.is_empty() {
            return Ok(());
        }
        let math = laravel::resolve::<dyn crate::math::MathOperations>()
            .await
            .map_err(Error::from_framework_transport)?;
        let bookkeeper = laravel::resolve::<crate::bookkeeper::BookkeeperService>()
            .await
            .map_err(Error::from_framework_transport)?;
        let assembler = laravel::resolve::<dyn BalanceUpdatedEventAssembler>()
            .await
            .map_err(Error::from_framework_transport)?;
        let mut committed = vec![None; balances.len()];
        let mut immediate = Vec::new();
        for (_, (wallet, deltas, receipt)) in balances {
            let receipt = receipt.lock().expect("committed balance lock").clone();
            match receipt {
                BalanceCommit::Updated { balance, ordinal } => {
                    let slot = committed
                        .get_mut(ordinal)
                        .ok_or_else(|| Error::runtime("Invalid committed balance ordinal"))?;
                    if slot.replace((wallet, balance)).is_some() {
                        return Err(Error::runtime("Duplicate committed balance ordinal"));
                    }
                }
                BalanceCommit::Absent => {}
                BalanceCommit::Pending if matches!(scope, Scope::Native(_)) => {
                    return Err(Error::runtime("Missing native balance commit receipt"));
                }
                BalanceCommit::Pending => {
                    if math.compare(
                        crate::math::text_decimal::exact_sum(deltas)?.into(),
                        0.into(),
                    )? != 0
                    {
                        let balance = crate::persistence::read_balance(&wallet).await?;
                        immediate.push((wallet, balance));
                    }
                }
            }
        }
        for (wallet, balance) in committed.into_iter().flatten().chain(immediate) {
            let state = wallet.record_state().expect("wallet state");
            state.set_attribute(
                "balance",
                crate::records::AttributeValue::Text(balance.clone()),
            );
            state.sync_original_attribute("balance");
            if !matches!(scope, Scope::Native(_)) {
                bookkeeper.sync(&wallet, balance).await?;
            }
            let event = assembler.create(&wallet)?;
            policy.dispatch(context, event).await?;
        }
        Ok(())
    }
}

// The SDK's boxed framework error exposes the carrier's source, so retain the
// logical outer wallet error explicitly across its after-commit boundary.
#[derive(Debug)]
pub(crate) struct DispatchFailure(pub(crate) Error);
impl std::fmt::Display for DispatchFailure {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        std::fmt::Display::fmt(&self.0, formatter)
    }
}
impl std::error::Error for DispatchFailure {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        Some(&self.0)
    }
}

/// Configurable buffered event dispatch. Default helpers never resolve this policy recursively.
#[async_trait::async_trait]
pub trait BufferedEventDispatcher: Send + Sync {
    async fn dispatch(
        &self,
        context: &DispatchContext,
        event: AssembledEvent,
    ) -> Result<(), Error> {
        context.default_dispatch(event).await
    }
    async fn flush(&self, context: &DispatchContext) -> Result<(), Error> {
        context.default_flush().await
    }
    async fn forgot(&self, context: &DispatchContext) -> Result<(), Error> {
        context.default_forgot().await
    }
    async fn lazy_flush(&self, context: &DispatchContext) -> Result<(), Error> {
        if !context.in_transaction() {
            self.flush(context).await?;
        }
        Ok(())
    }
}
#[derive(Default)]
pub struct DefaultBufferedEventDispatcher;
#[async_trait::async_trait]
impl BufferedEventDispatcher for DefaultBufferedEventDispatcher {}

/// Actual native connection and owned queue, supplied by DispatcherService.
#[derive(Clone)]
pub struct DispatchContext {
    queue: Arc<Queue>,
    connection: laravel::db::AnyConnection,
    scope: Scope,
    owner: Scope,
    token: Option<u64>,
}
impl DispatchContext {
    pub fn in_transaction(&self) -> bool {
        self.connection.in_transaction()
    }
    pub fn connection_name(&self) -> &str {
        self.connection.name()
    }
    pub async fn default_dispatch(&self, event: AssembledEvent) -> Result<(), Error> {
        self.queue.remember(self);
        let id = self
            .token
            .unwrap_or_else(|| self.queue.sequence.fetch_add(1, Ordering::Relaxed));
        self.queue
            .entries
            .lock()
            .expect("event queue lock")
            .entry(self.scope)
            .or_default()
            .push((id, QueuedEvent::Ready(event)));
        Ok(())
    }
    pub async fn default_flush(&self) -> Result<(), Error> {
        self.queue.flush_ready(self).await
    }
    pub async fn default_forgot(&self) -> Result<(), Error> {
        drop(self.queue.take_ready(self));
        Ok(())
    }
}
impl DispatcherService {
    async fn context(&self) -> Result<DispatchContext, Error> {
        let connection = laravel::resolve::<crate::database::ConnectionService>()
            .await
            .map_err(Error::from_framework_transport)?
            .get()
            .clone();
        Ok(self.context_on(connection))
    }
    /// Buffer an actual event; the application's native transaction callback flushes at commit.
    pub async fn dispatch(&self, event: AssembledEvent) -> Result<(), Error> {
        self.dispatch_on(event, self.context().await?.connection)
            .await?;
        Ok(())
    }
    pub async fn flush(&self) -> Result<(), Error> {
        Self::policy().await?.flush(&self.context().await?).await
    }
    pub async fn forgot(&self) -> Result<(), Error> {
        Self::policy().await?.forgot(&self.context().await?).await
    }
    pub async fn lazy_flush(&self) -> Result<(), Error> {
        Self::policy()
            .await?
            .lazy_flush(&self.context().await?)
            .await
    }
}
