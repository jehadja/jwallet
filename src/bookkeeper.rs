//! Cached wallet balances with cold-miss recovery through owned wallet locks.
use crate::{
    Error, ErrorKind, NumberInput, lock::LockService, models::Wallet, storage::StorageOperations,
};
use std::{collections::HashMap, future::Future, pin::Pin, sync::Arc};

pub struct BookkeeperService {
    storage: Arc<dyn StorageOperations>,
    locks: Arc<LockService>,
}
impl BookkeeperService {
    pub fn new(storage: Arc<dyn StorageOperations>, locks: Arc<LockService>) -> Self {
        Self { storage, locks }
    }

    pub async fn multi_amount(
        &self,
        wallets: Vec<(String, Arc<Wallet>)>,
    ) -> Result<Vec<(String, String)>, Error> {
        let wallets: Vec<_> = wallets
            .iter()
            .map(|(key, wallet)| (key.as_str(), wallet.as_ref()))
            .collect();
        self.read_balances(&wallets).await
    }
    pub async fn multi_sync(&self, values: Vec<(String, NumberInput)>) -> Result<bool, Error> {
        self.storage.multi_sync(values).await
    }
    pub(crate) async fn publish(
        &self,
        values: Vec<(String, NumberInput)>,
    ) -> Result<Vec<String>, Error> {
        self.storage.publish(values).await
    }
    pub async fn sync(
        &self,
        wallet: &Wallet,
        value: impl Into<NumberInput>,
    ) -> Result<bool, Error> {
        self.storage.sync(&wallet.uuid(), value.into()).await
    }
    pub async fn amount(&self, wallet: &Wallet) -> Result<String, Error> {
        let key = wallet.uuid();
        Ok(self
            .read_balances(&[(key.as_str(), wallet)])
            .await?
            .pop()
            .expect("one wallet produces one balance")
            .1)
    }
    /// Wallet posting reads use the writer. Direct Bookkeeper reads retain
    /// their lower-level cache semantics. A warm cache can be process-local
    /// or contain a precommit value from a transaction still in progress.
    pub(crate) async fn posting_base(&self, wallet: &Wallet) -> Result<(String, String), Error> {
        let cached = self.amount(wallet).await?;
        if !wallet.exists() {
            return Ok((cached.clone(), cached));
        }
        let stored = crate::persistence::read_wallet_balance(wallet, true).await?;
        let logical = wallet.logical_balance(&stored, &cached);
        Ok((stored, logical))
    }

    pub async fn increase(
        &self,
        wallet: &Wallet,
        value: impl Into<NumberInput>,
    ) -> Result<String, Error> {
        let stored = if wallet.exists() {
            Some(crate::persistence::read_wallet_balance(wallet, true).await?)
        } else {
            None
        };
        let value = self.increase_cached(wallet, value).await?;
        wallet.set_balance_override(
            stored
                .filter(|sql| *sql != value)
                .map(|sql| (sql, value.clone())),
        );
        Ok(value)
    }

    async fn increase_cached(
        &self,
        wallet: &Wallet,
        value: impl Into<NumberInput>,
    ) -> Result<String, Error> {
        let key = wallet.uuid();
        let values = vec![(key.clone(), value.into())];
        match self.storage.multi_increase(values.clone()).await {
            Ok(mut result) => Ok(result.pop().expect("one increment produces one value").1),
            Err(error) => {
                let missing = missing_keys(&error)?;
                self.seed_missing(&[(key.as_str(), wallet)], missing)
                    .await?;
                Ok(self
                    .storage
                    .multi_increase(values)
                    .await?
                    .pop()
                    .expect("one increment produces one value")
                    .1)
            }
        }
    }
    pub async fn forget(&self, wallet: &Wallet) -> Result<bool, Error> {
        wallet.set_balance_override(None);
        self.storage.forget(&wallet.uuid()).await
    }
    pub async fn multi_increase(
        &self,
        wallets: Vec<(String, Arc<Wallet>)>,
        values: Vec<(String, NumberInput)>,
    ) -> Result<Vec<(String, String)>, Error> {
        match self.storage.multi_increase(values.clone()).await {
            Ok(result) => Ok(result),
            Err(error) => {
                let missing = missing_keys(&error)?;
                let wallets: Vec<_> = wallets
                    .iter()
                    .map(|(key, wallet)| (key.as_str(), wallet.as_ref()))
                    .collect();
                self.seed_missing(&wallets, missing).await?;
                self.storage.multi_increase(values).await
            }
        }
    }
    async fn read_balances(
        &self,
        wallets: &[(&str, &Wallet)],
    ) -> Result<Vec<(String, String)>, Error> {
        let keys: Vec<_> = wallets.iter().map(|(key, _)| (*key).to_owned()).collect();
        match self.storage.multi_get(&keys).await {
            Ok(values) => Ok(values),
            Err(error) => {
                let missing = missing_keys(&error)?;
                self.seed_missing(wallets, missing).await?;
                self.storage.multi_get(&keys).await
            }
        }
    }
    async fn seed_missing(
        &self,
        wallets: &[(&str, &Wallet)],
        keys: &[String],
    ) -> Result<(), Error> {
        let wallets: HashMap<_, _> = wallets.iter().copied().collect();
        let mut keys = keys.to_vec();
        keys.sort_unstable();
        keys.dedup();
        self.seed_locked(&wallets, &keys, 0).await
    }
    // Box only the recursive cold-miss lock chain; ordinary cache hits allocate no lock futures.
    fn seed_locked<'a>(
        &'a self,
        wallets: &'a HashMap<&'a str, &'a Wallet>,
        keys: &'a [String],
        index: usize,
    ) -> Pin<Box<dyn Future<Output = Result<(), Error>> + Send + 'a>> {
        Box::pin(async move {
            if let Some(key) = keys.get(index) {
                return self
                    .locks
                    .wallet_block(key, async || {
                        if crate::database::commit_scope_id().is_some()
                            && let Some(lease) = self.locks.capture_lease(key)
                        {
                            crate::database::on_rollback(Box::new(move || {
                                Box::pin(async move {
                                    lease
                                        .finish()
                                        .await
                                        .map_err(Error::from_framework_transport)
                                })
                            }));
                        }
                        self.seed_locked(wallets, keys, index + 1).await
                    })
                    .await;
            }
            // Another owner may have populated an entry while we waited. Keep its live value.
            let error = match self.storage.multi_get(keys).await {
                Ok(_) => return Ok(()),
                Err(error) => error,
            };
            let missing = missing_keys(&error)?;
            let mut values = Vec::with_capacity(missing.len());
            for key in missing {
                let wallet = wallets.get(key.as_str()).ok_or_else(|| error.clone())?;
                // An older model handle can outlive both a newer deposit and
                // the cache entry. Read the persisted amount under the lock.
                let amount = if wallet.exists() {
                    crate::persistence::read_balance(wallet).await?.into()
                } else {
                    wallet.raw_original_balance()
                };
                values.push((key.clone(), amount));
            }
            self.storage.multi_sync(values).await?;
            Ok(())
        })
    }
}
fn missing_keys(error: &Error) -> Result<&[String], Error> {
    if error.kind() == ErrorKind::RecordNotFound
        && let Some(keys) = error.missing_keys()
    {
        return Ok(keys);
    }
    Err(error.clone())
}
