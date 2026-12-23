//! Task-scoped pending balances and commit-bound synchronization of retained records.
use crate::{Error, bookkeeper::BookkeeperService, math::MathOperations, models::Wallet};
use std::{
    sync::{
        Arc, Mutex,
        atomic::{AtomicU64, Ordering},
    },
    thread::ThreadId,
};

pub mod scratch;
use scratch::{DefaultRegulatorScratch, RegulatorScratch, ScratchContext};

#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
enum Scope {
    Native(u64),
    Owned(u64),
    Task(tokio::task::Id),
    Root(ThreadId),
}
impl Scope {
    fn wallet(wallet: &Wallet) -> Self {
        crate::persistence::wallet_route(wallet)
            .ok()
            .and_then(|route| route.connection.transaction_scope())
            .map_or_else(Self::current, |scope| Self::Native(scope.id()))
    }
    fn current() -> Self {
        if let Some(id) = crate::database::commit_scope_id() {
            return Self::Owned(id);
        }
        tokio::task::try_id().map_or_else(|| Self::Root(std::thread::current().id()), Self::Task)
    }
}
type CommitOutcome = Arc<dyn Fn() -> bool + Send + Sync>;

struct Pending {
    entries: Vec<(u64, String)>,
    total: String,
    stored: bool,
    wallet: Option<Arc<Wallet>>,
    committed_balance: Arc<Mutex<crate::events::BalanceCommit>>,
}
impl Default for Pending {
    fn default() -> Self {
        Self {
            entries: Vec::new(),
            total: "0".into(),
            stored: false,
            wallet: None,
            committed_balance: Arc::default(),
        }
    }
}
#[derive(Clone)]
pub struct RegulatorService {
    math: Arc<dyn MathOperations>,
    bookkeeper: Arc<BookkeeperService>,
    scratch: Arc<dyn RegulatorScratch>,
    pending: Arc<Mutex<indexmap::IndexMap<(Scope, String), Pending>>>,
    sequence: Arc<AtomicU64>,
}
impl RegulatorService {
    pub fn new(math: Arc<dyn MathOperations>, bookkeeper: Arc<BookkeeperService>) -> Self {
        Self {
            math,
            bookkeeper,
            scratch: Arc::new(DefaultRegulatorScratch),
            pending: Arc::default(),
            sequence: Arc::new(AtomicU64::new(1)),
        }
    }
    pub fn with_scratch(mut self, scratch: Arc<dyn RegulatorScratch>) -> Self {
        self.scratch = scratch;
        self
    }
    fn scratch_context(&self, wallet: &Wallet) -> ScratchContext {
        ScratchContext::new(self.clone(), Scope::wallet(wallet), wallet.uuid())
    }
    pub(crate) fn begin_callback(&self) -> Arc<dyn Fn() + Send + Sync> {
        let pending = self.pending.clone();
        Arc::new(move || {
            let scope = Scope::current();
            pending
                .lock()
                .expect("pending balance lock")
                .retain(|(owner, _), _| *owner != scope);
        })
    }
    pub fn diff(&self, wallet: &Wallet) -> Result<String, Error> {
        match self.scratch.get(&self.scratch_context(wallet)) {
            Ok(value) => self.math.round(value.into(), 0),
            Err(error)
                if error.kind() == crate::ErrorKind::RecordNotFound
                    && error.origin() == crate::ErrorOrigin::Package =>
            {
                Ok("0".into())
            }
            Err(error) => Err(error),
        }
    }
    pub async fn amount(&self, wallet: &Wallet) -> Result<String, Error> {
        self.math.round(
            self.math
                .add(
                    self.bookkeeper.posting_base(wallet).await?.1.into(),
                    self.diff(wallet)?.into(),
                    None,
                )?
                .into(),
            0,
        )
    }
    fn persist(&self, wallet: &Wallet) -> ScratchContext {
        let scope = Scope::wallet(wallet);
        let uuid = wallet.uuid();
        self.pending
            .lock()
            .expect("pending balance lock")
            .entry((scope, uuid.clone()))
            .or_default()
            .wallet = Some(Arc::new(wallet.shared_handle()));
        ScratchContext::new(self.clone(), scope, uuid)
    }
    fn forget_at(&self, scope: Scope, uuid: &str) -> Result<bool, Error> {
        if let Some(entry) = self
            .pending
            .lock()
            .expect("pending balance lock")
            .get_mut(&(scope, uuid.to_owned()))
        {
            entry.wallet = None;
            // A staged event can outlive explicit removal of its participant.
            // Absence is intentional here, unlike a missing precommit callback.
            *entry
                .committed_balance
                .lock()
                .expect("committed balance lock") = crate::events::BalanceCommit::Absent;
        }
        let result =
            self.scratch
                .forget(&ScratchContext::new(self.clone(), scope, uuid.to_owned()));
        let mut pending = self.pending.lock().expect("pending balance lock");
        let key = (scope, uuid.to_owned());
        if pending.get(&key).is_some_and(|entry| {
            !entry.stored && entry.wallet.is_none() && entry.entries.is_empty()
        }) {
            pending.shift_remove(&key);
        }
        result
    }
    pub async fn forget(&self, wallet: &Wallet) -> Result<bool, Error> {
        self.forget_at(Scope::wallet(wallet), &wallet.uuid())
    }
    fn increase_scratch(
        &self,
        context: &ScratchContext,
        amount: crate::NumberInput,
    ) -> Result<(), Error> {
        match self.scratch.increase(context, amount.clone()) {
            Ok(_) => Ok(()),
            Err(error)
                if error.kind() == crate::ErrorKind::RecordNotFound
                    && error.origin() == crate::ErrorOrigin::Package =>
            {
                self.scratch
                    .sync(context, self.math.round(amount, 0)?.into())?;
                Ok(())
            }
            Err(error) => Err(error),
        }
    }
    pub async fn increase(
        &self,
        wallet: &Wallet,
        amount: impl Into<crate::NumberInput>,
    ) -> Result<String, Error> {
        let amount = amount.into();
        if crate::persistence::wallet_route(wallet)?
            .connection
            .in_transaction()
        {
            return self.stage_amount(wallet, amount).await;
        }
        let context = self.persist(wallet);
        self.increase_scratch(&context, amount)?;
        self.amount(wallet).await
    }
    /// Replace the pending adjustment needed for the requested logical amount.
    pub async fn sync(
        &self,
        wallet: &Wallet,
        value: impl Into<crate::NumberInput>,
    ) -> Result<bool, Error> {
        let context = self.persist(wallet);
        let delta = self
            .math
            .sub(value.into(), self.amount(wallet).await?.into(), None)?;
        let replacement = self.math.round(delta.into(), 0)?;
        if crate::persistence::wallet_route(wallet)?
            .connection
            .in_transaction()
        {
            self.stage_mutation(wallet, |context| {
                self.scratch.sync(context, replacement.into())
            })
            .await
        } else {
            self.scratch.sync(&context, replacement.into())
        }
    }
    pub async fn decrease(
        &self,
        wallet: &Wallet,
        value: impl Into<crate::NumberInput>,
    ) -> Result<String, Error> {
        self.increase(wallet, self.math.negative(value.into())?)
            .await
    }
    pub async fn committing(&self) -> Result<(), Error> {
        let connection = laravel::resolve::<crate::database::ConnectionService>()
            .await
            .map_err(Error::from_framework_transport)?;
        let scope = connection
            .get()
            .transaction_scope()
            .map_or_else(Scope::current, |scope| Scope::Native(scope.id()));
        self.commit_pending(scope, connection.get(), Arc::new(|| true))
            .await
    }
    pub async fn committed(&self) -> Result<(), Error> {
        let connection = laravel::resolve::<crate::database::ConnectionService>()
            .await
            .map_err(Error::from_framework_transport)?;
        let scope = connection
            .get()
            .transaction_scope()
            .map_or_else(Scope::current, |scope| Scope::Native(scope.id()));
        let mut updates: Vec<_> = self
            .pending
            .lock()
            .expect("pending balance lock")
            .iter()
            .filter(|((owner, _), _)| *owner == scope)
            .filter_map(|(_, entry)| {
                entry.wallet.clone().map(|wallet| {
                    (
                        wallet,
                        entry
                            .committed_balance
                            .lock()
                            .expect("committed balance lock")
                            .clone(),
                    )
                })
            })
            .collect();
        updates.sort_by_key(|(_, receipt)| match receipt {
            crate::events::BalanceCommit::Updated { ordinal, .. } => *ordinal,
            _ => usize::MAX,
        });
        let result = async {
            let assembler = laravel::resolve::<dyn crate::events::BalanceUpdatedEventAssembler>()
                .await
                .map_err(Error::from_framework_transport)?;
            for (wallet, receipt) in updates {
                if let crate::events::BalanceCommit::Updated { balance, .. } = receipt {
                    let state = wallet.record_state().expect("wallet state");
                    state.set_attribute("balance", crate::records::AttributeValue::Text(balance));
                    state.sync_original_attribute("balance");
                    laravel::resolve::<crate::events::DispatcherService>()
                        .await
                        .map_err(Error::from_framework_transport)?
                        .dispatch(assembler.create(&wallet)?)
                        .await?;
                }
            }
            Ok(())
        }
        .await;
        laravel::resolve::<crate::events::DispatcherService>()
            .await
            .map_err(Error::from_framework_transport)?
            .flush()
            .await?;
        self.purge().await?;
        result
    }
    pub async fn purge(&self) -> Result<(), Error> {
        let connection = laravel::resolve::<crate::database::ConnectionService>()
            .await
            .map_err(Error::from_framework_transport)?;
        let scope = connection
            .get()
            .transaction_scope()
            .map_or_else(Scope::current, |scope| Scope::Native(scope.id()));
        let result = self.purge_scope(scope).await;
        laravel::resolve::<crate::events::DispatcherService>()
            .await
            .map_err(Error::from_framework_transport)?
            .forgot()
            .await?;
        result
    }
    /// Native coordinator has already flushed; it owns the final selected dispatcher cleanup.
    pub(crate) async fn purge_native(&self, id: u64) -> Result<(), Error> {
        self.purge_scope(Scope::Native(id)).await
    }
    async fn purge_scope(&self, scope: Scope) -> Result<(), Error> {
        let wallets: Vec<_> = self
            .pending
            .lock()
            .expect("pending balance lock")
            .iter()
            .filter(|((owner, _), _)| *owner == scope)
            .filter_map(|((_, uuid), entry)| {
                entry.wallet.clone().map(|wallet| (uuid.clone(), wallet))
            })
            .collect();
        let keys: Vec<_> = wallets.iter().map(|(key, _)| key.as_str()).collect();
        laravel::resolve::<crate::lock::LockService>()
            .await
            .map_err(Error::from_framework_transport)?
            .releases(&keys)
            .await?;
        // Committed receipts and pending storage are independent: a false/error delete
        // must not make an old receipt eligible for a subsequent public committed().
        for (_, wallet) in &wallets {
            if let Some(entry) = self
                .pending
                .lock()
                .expect("pending balance lock")
                .get(&(scope, wallet.uuid()))
            {
                *entry
                    .committed_balance
                    .lock()
                    .expect("committed balance lock") = crate::events::BalanceCommit::Absent;
            }
        }
        for (uuid, _) in wallets {
            self.forget_at(scope, &uuid)?;
        }
        Ok(())
    }
    fn remove(&self, scope: Scope, uuid: &str, id: u64) {
        let mut pending = self.pending.lock().expect("pending balance lock");
        let key = (scope, uuid.to_owned());
        if let Some(entry) = pending.get_mut(&key) {
            if let Some(index) = entry.entries.iter().position(|(stage, _)| *stage == id) {
                let (_, amount) = entry.entries.remove(index);
                entry.total = self
                    .math
                    .sub(entry.total.clone().into(), amount.into(), Some(0))
                    .expect("validated exact pending amount");
            }
            if entry.entries.is_empty() {
                pending.shift_remove(&key);
            }
        }
    }
    /// The callback owns cleanup: rollback or cancellation drops it without changing originals.
    pub(crate) async fn stage(&self, wallet: &Wallet, delta: String) -> Result<String, Error> {
        // A ledger mutation must join its wallet's native SQL transaction.
        // Public manual adjustments use increase/sync and have their own lifecycle.
        if !crate::persistence::wallet_route(wallet)?
            .connection
            .in_transaction()
        {
            return Err(Error::connection_mismatch());
        }
        self.stage_amount(wallet, delta.into()).await
    }
    async fn stage_amount(
        &self,
        wallet: &Wallet,
        delta: crate::NumberInput,
    ) -> Result<String, Error> {
        self.stage_mutation(wallet, |context| self.increase_scratch(context, delta))
            .await?;
        self.amount(wallet).await
    }
    async fn stage_mutation<T>(
        &self,
        wallet: &Wallet,
        mutate: impl FnOnce(&ScratchContext) -> Result<T, Error>,
    ) -> Result<T, Error> {
        let route = crate::persistence::wallet_route(wallet)?;
        let context = self.persist(wallet);
        if !route.connection.in_transaction() {
            return mutate(&context);
        }
        let id = self.sequence.fetch_add(1, Ordering::Relaxed);
        let scope = Scope::wallet(wallet);
        let uuid = wallet.uuid();
        let before = {
            let mut pending = self.pending.lock().expect("pending balance lock");
            let entry = pending
                .get_mut(&(scope, uuid.clone()))
                .expect("persisted participant");
            entry.entries.push((id, "0".into()));
            entry.total.clone()
        };
        let guard = Stage {
            regulator: self.clone(),
            scope,
            uuid: uuid.clone(),
            id,
            active: true,
        };
        let value = mutate(&context);
        let (effective, committed_balance) = {
            let mut pending = self.pending.lock().expect("pending balance lock");
            let entry = pending.get_mut(&(scope, uuid)).expect("owned participant");
            let effective = self
                .math
                .sub(entry.total.clone().into(), before.into(), Some(0))?;
            entry
                .entries
                .iter_mut()
                .find(|(stage, _)| *stage == id)
                .expect("owned stage")
                .1 = effective.clone();
            (effective, entry.committed_balance.clone())
        };
        let value = value?;
        laravel::resolve::<crate::events::DispatcherService>()
            .await
            .map_err(Error::from_framework_transport)?
            .balance_changed(wallet, effective, committed_balance, self.clone())
            .await?;
        if let Some(native) = route.connection.transaction_scope() {
            let regulator = self.clone();
            let committed: CommitOutcome = Arc::new(move || native.is_committed());
            let connection = route.connection.clone();
            route
                .connection
                .before_commit_once(Arc::as_ptr(&self.pending) as usize, move || async move {
                    regulator
                        .commit_pending(scope, &connection, committed)
                        .await
                        .map_err(Into::into)
                })
                .await
                .map_err(Error::from_framework_transport)?;
        }
        route
            .connection
            .after_commit(move || async move {
                guard.complete();
                Ok(())
            })
            .await
            .map_err(Error::from_framework_transport)?;
        Ok(value)
    }
    async fn commit_pending(
        &self,
        scope: Scope,
        connection: &laravel::db::AnyConnection,
        committed: CommitOutcome,
    ) -> Result<(), Error> {
        let pending: Vec<_> = self
            .pending
            .lock()
            .expect("pending balance lock")
            .iter()
            .filter(|((owner, _), _)| *owner == scope)
            .filter_map(|((_, uuid), entry)| {
                entry.wallet.as_ref().map(|wallet| {
                    (
                        uuid.clone(),
                        wallet.clone(),
                        entry.committed_balance.clone(),
                    )
                })
            })
            .collect();
        let mut wallets = Vec::new();
        let mut balances = Vec::new();
        let mut publication = Vec::new();
        let mut expected_balances = std::collections::BTreeMap::new();
        let mut previous = Vec::new();
        for (uuid, wallet, _) in &pending {
            if crate::persistence::wallet_route(wallet)?.connection.name() != connection.name() {
                return Err(Error::connection_mismatch());
            }
            let id = crate::persistence::integer_key(wallet.key().as_ref())?;
            wallets.push((id, wallet.clone()));
            let delta = self.diff(wallet)?;
            if self.math.compare(delta.clone().into(), 0.into())? == 0 {
                continue;
            }
            let (stored, base) = self.bookkeeper.posting_base(wallet).await?;
            let next = self.math.round(
                self.math
                    .add(base.clone().into(), delta.into(), None)?
                    .into(),
                0,
            )?;
            expected_balances.insert(id, stored);
            previous.push((uuid.clone(), base.into()));
            balances.push((id, next.clone()));
            publication.push((uuid.clone(), next));
        }
        if balances.is_empty() {
            for (_, _, receipt) in &pending {
                let mut receipt = receipt.lock().expect("committed balance lock");
                if matches!(*receipt, crate::events::BalanceCommit::Pending) {
                    *receipt = crate::events::BalanceCommit::Absent;
                }
            }
            return Ok(());
        }
        let columns = laravel::resolve::<dyn crate::projector::WalletBatchProjector>()
            .await
            .map_err(Error::from_framework_transport)?
            .project(&balances, &wallets)
            .await?;
        // Some custom projectors deliberately store a separate representation.
        // Remember that pair only for the model that explicitly requested it.
        let mut overrides = std::collections::BTreeMap::new();
        for (id, fields) in &columns {
            for (name, value) in fields {
                if name == "balance"
                    && let crate::records::AttributeValue::Text(text) = value
                {
                    overrides.insert(*id, text.clone());
                }
            }
        }
        let expected = balances.len() as u64;
        let updated_rows = laravel::resolve::<dyn crate::repository::WalletBalanceRepository>()
            .await
            .map_err(Error::from_framework_transport)?
            .update_checked(
                &wallets,
                &expected_balances,
                balances
                    .into_iter()
                    .map(|(id, balance)| (id, balance.into()))
                    .collect(),
                columns,
            )
            .await?;
        // Fail before publishing cache values or acknowledging the SQL commit.
        // A missing participant must never leave a ledger-only movement.
        if updated_rows != expected {
            return Err(Error::runtime("Incomplete wallet balance update"));
        }
        let restoration = Arc::new(BalanceRestoration {
            bookkeeper: self.bookkeeper.clone(),
            previous: Mutex::new(Some(previous)),
            finished: tokio::sync::Mutex::default(),
        });
        let restore_on_rollback = restoration.clone();
        crate::database::on_rollback(Box::new(move || {
            Box::pin(async move { restore_on_rollback.restore().await })
        }));
        let cleanup = RestoreBalance {
            restoration,
            committed,
        };
        connection
            .after_commit(move || async move {
                drop(cleanup);
                Ok(())
            })
            .await
            .map_err(Error::from_framework_transport)?;
        // A cache miss here would reload the new SQL value. Never increment
        // it again. Publish the exact values calculated before the write.
        let order = self
            .bookkeeper
            .publish(
                publication
                    .iter()
                    .map(|(key, value)| (key.clone(), value.clone().into()))
                    .collect(),
            )
            .await?;
        let mut ordinals: std::collections::HashMap<_, _> = order
            .into_iter()
            .enumerate()
            .map(|(ordinal, key)| (key, ordinal))
            .collect();
        let mut updates = publication.into_iter().peekable();
        for ((uuid, wallet, receipt), (id, _)) in pending.iter().zip(&wallets) {
            let next = match updates.next_if(|(key, _)| key == uuid) {
                Some((_, balance)) => {
                    let ordinal = ordinals
                        .remove(uuid)
                        .ok_or_else(|| Error::runtime("Missing published balance"))?;
                    if let Some(stored) = overrides.remove(id) {
                        wallet.set_balance_override(Some((stored, balance.clone())));
                    }
                    crate::events::BalanceCommit::Updated { balance, ordinal }
                }
                None => crate::events::BalanceCommit::Absent,
            };
            *receipt.lock().expect("committed balance lock") = next;
        }
        Ok(())
    }
}
struct Stage {
    regulator: RegulatorService,
    scope: Scope,
    uuid: String,
    id: u64,
    active: bool,
}
impl Stage {
    fn complete(mut self) {
        self.active = false;
        let mut pending = self.regulator.pending.lock().expect("pending balance lock");
        let key = (self.scope, self.uuid.clone());
        if let Some(entry) = pending.get_mut(&key) {
            entry.entries.retain(|(id, _)| *id != self.id);
            if entry.entries.is_empty() {
                pending.shift_remove(&key);
            }
        }
    }
}
impl Drop for Stage {
    fn drop(&mut self) {
        if self.active {
            self.regulator.remove(self.scope, &self.uuid, self.id);
        }
    }
}

struct BalanceRestoration {
    bookkeeper: Arc<BookkeeperService>,
    previous: Mutex<Option<Vec<(String, crate::NumberInput)>>>,
    finished: tokio::sync::Mutex<Option<Result<(), Error>>>,
}
impl BalanceRestoration {
    async fn restore(&self) -> Result<(), Error> {
        let mut finished = self.finished.lock().await;
        if let Some(result) = &*finished {
            return result.clone();
        }
        let values = self
            .previous
            .lock()
            .expect("balance restoration lock")
            .clone()
            .unwrap_or_default();
        let result = self.bookkeeper.multi_sync(values).await.map(drop);
        if result.is_ok() {
            self.previous
                .lock()
                .expect("balance restoration lock")
                .take();
        }
        *finished = Some(result.clone());
        result
    }
}
struct RestoreBalance {
    restoration: Arc<BalanceRestoration>,
    committed: CommitOutcome,
}
impl Drop for RestoreBalance {
    fn drop(&mut self) {
        if !(self.committed)() {
            let restoration = self.restoration.clone();
            let _ = laravel::task::background(async move {
                restoration.restore().await.map_err(Into::into)
            });
        }
    }
}

#[cfg(test)]
#[path = "regulator/restoration_checks.rs"]
mod restoration_checks;
