//! Ordered wallet ownership and a single outer database-result boundary.
use crate::{
    Error,
    cast::WalletCast,
    database::{DatabaseService, TransactionFailure, TransactionValue},
    lock::LockService,
    models::WalletTarget,
};
use std::sync::Arc;
pub struct AtomicService {
    cast: Arc<dyn WalletCast>,
    locks: Arc<LockService>,
    database: Arc<DatabaseService>,
    state: Option<(
        Arc<dyn crate::balance_state::BalanceState>,
        Arc<crate::bookkeeper::BookkeeperService>,
    )>,
}
impl AtomicService {
    pub fn new(
        cast: Arc<dyn WalletCast>,
        locks: Arc<LockService>,
        database: Arc<DatabaseService>,
    ) -> Self {
        Self {
            cast,
            locks,
            database,
            state: None,
        }
    }
    pub fn with_state(
        mut self,
        state: Arc<dyn crate::balance_state::BalanceState>,
        bookkeeper: Arc<crate::bookkeeper::BookkeeperService>,
    ) -> Self {
        self.state = Some((state, bookkeeper));
        self
    }
    pub async fn block<T, F>(&self, target: WalletTarget<'_>, callback: F) -> Result<T, Error>
    where
        T: TransactionValue,
        F: AsyncFnOnce() -> Result<T, Error>,
    {
        self.blocks(vec![target], callback).await
    }
    pub async fn blocks<T, F>(
        &self,
        targets: Vec<WalletTarget<'_>>,
        callback: F,
    ) -> Result<T, Error>
    where
        T: TransactionValue,
        F: AsyncFnOnce() -> Result<T, Error>,
    {
        let mut wallets = indexmap::IndexMap::new();
        for target in targets {
            let wallet = self.cast.get_wallet(target, true).await?;
            self.database.check_wallet_connection(&wallet)?;
            if !self.locks.is_blocked(&wallet.uuid()) {
                wallets.insert(wallet.uuid(), wallet);
            }
        }
        self.with_wallets(wallets, None, callback).await
    }
    pub(crate) async fn block_with_wallet<T, F>(
        &self,
        target: WalletTarget<'_>,
        callback: F,
    ) -> Result<T, Error>
    where
        T: TransactionValue,
        F: AsyncFnOnce(Arc<crate::models::Wallet>) -> Result<T, Error>,
    {
        let wallet = self.cast.get_wallet(target, true).await?;
        self.block_selected(wallet.clone(), async || callback(wallet).await)
            .await
    }
    /// Enter the same native atomic scope after its caller has already selected the wallet.
    pub(crate) async fn block_selected<T, F>(
        &self,
        wallet: Arc<crate::models::Wallet>,
        callback: F,
    ) -> Result<T, Error>
    where
        T: TransactionValue,
        F: AsyncFnOnce() -> Result<T, Error>,
    {
        self.database.check_wallet_connection(&wallet)?;
        let mut wallets = indexmap::IndexMap::new();
        if !self.locks.is_blocked(&wallet.uuid()) {
            wallets.insert(wallet.uuid(), wallet);
        }
        self.with_wallets(wallets, None, callback).await
    }
    /// Lock both known endpoints in one order before starting SQL. Keep the
    /// receiver lazy when it has not been loaded. Casting it here can create a
    /// new wallet even if validation subsequently rejects the transfer.
    pub(crate) async fn block_transfer<T, F>(
        &self,
        from: WalletTarget<'_>,
        to: WalletTarget<'_>,
        callback: F,
    ) -> Result<T, Error>
    where
        T: TransactionValue,
        F: AsyncFnOnce() -> Result<T, Error>,
    {
        let sender = self.cast.get_wallet(from, true).await?;
        self.database.check_wallet_connection(&sender)?;
        let key = sender.uuid();
        if self.locks.is_blocked(&key) {
            return callback().await;
        }
        let receiver = match to {
            WalletTarget::Wallet(wallet) if wallet.exists() => Some(wallet.uuid()),
            WalletTarget::Holder(owner) => match owner.holder_ref().wallet_relation_state() {
                crate::models::CachedWallet::Loaded(wallet) if wallet.exists() => {
                    Some(wallet.uuid())
                }
                _ => None,
            },
            _ => None,
        };
        self.with_wallets(
            indexmap::IndexMap::from([(key, sender)]),
            receiver,
            callback,
        )
        .await
    }

    async fn with_wallets<T, F>(
        &self,
        wallets: indexmap::IndexMap<String, Arc<crate::models::Wallet>>,
        receiver_lock: Option<String>,
        callback: F,
    ) -> Result<T, Error>
    where
        T: TransactionValue,
        F: AsyncFnOnce() -> Result<T, Error>,
    {
        let keys = wallets.keys().cloned().collect::<Vec<_>>();
        if keys.is_empty() {
            return callback().await;
        }
        // Stable acquisition order avoids opposite-direction batch deadlocks.
        // State hooks observe first-seen participant order, independently of lock order.
        let mut lock_keys = keys.clone();
        // The additional lock is for exclusion only. State callbacks retain
        // the original participants and first-seen order.
        if let Some(key) = receiver_lock
            && !wallets.contains_key(&key)
            && !self.locks.is_blocked(&key)
        {
            lock_keys.push(key);
        }
        lock_keys.sort_unstable();
        let mut scope = None;
        let mut acknowledged = false;
        let result = self
            .with_locks(&lock_keys, async || {
                if let Some((state, bookkeeper)) = &self.state {
                    let bookkeeper = bookkeeper.clone();
                    let objects = wallets.into_iter().collect();
                    scope = Some(state.fork(
                        &keys,
                        Box::new(move || {
                            Box::pin(async move { bookkeeper.multi_amount(objects).await })
                        }),
                    )?);
                }
                self.database
                    .transaction_observed(
                        async || callback().await.map_err(TransactionFailure::Thrown),
                        &mut acknowledged,
                    )
                    .await
            })
            .await;
        // PHP finally runs outside the database and lock boundaries. The owned
        // lease also cleans up unfinished keys on cancellation or a hook error.
        let mark_outcome = |error: Error| {
            if acknowledged {
                error.after_sql_commit()
            } else {
                error
            }
        };
        if let Some((state, _)) = &self.state {
            for key in &keys {
                state
                    .drop_key(key, scope.as_deref())
                    .map_err(mark_outcome)?;
            }
        }
        result.map_err(mark_outcome)
    }
    async fn with_locks<T, F>(&self, keys: &[String], callback: F) -> Result<T, Error>
    where
        T: TransactionValue,
        F: AsyncFnOnce() -> Result<T, Error>,
    {
        if let Some((key, rest)) = keys.split_first() {
            self.locks
                .wallet_block(key, async || {
                    Box::pin(self.with_locks(rest, callback)).await
                })
                .await
        } else {
            callback().await
        }
    }
}
