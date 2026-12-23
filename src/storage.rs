//! Rounded wallet values stored through the configured framework cache.
use crate::{Error, NumberInput};
use std::{sync::Arc, time::Duration};

#[async_trait::async_trait]
pub trait StorageOperations: Send + Sync {
    async fn sync(&self, key: &str, value: NumberInput) -> Result<bool, Error>;
    async fn get(&self, key: &str) -> Result<String, Error>;
    async fn forget(&self, key: &str) -> Result<bool, Error>;
    /// Clear the entire backing store. Use [`Self::forget`] for one wallet.
    async fn flush(&self) -> Result<bool, Error>;
    async fn multi_get(&self, keys: &[String]) -> Result<Vec<(String, String)>, Error>;
    async fn multi_sync(&self, values: Vec<(String, NumberInput)>) -> Result<bool, Error>;
    /// Publish precomputed totals and return keys in balance-event order.
    async fn publish(&self, values: Vec<(String, NumberInput)>) -> Result<Vec<String>, Error> {
        let keys = values.iter().map(|(key, _)| key.clone()).collect();
        if !self.multi_sync(values).await? {
            return Err(Error::runtime("Wallet balance cache write failed"));
        }
        Ok(keys)
    }
    async fn increase(&self, key: &str, value: NumberInput) -> Result<String, Error>;
    async fn multi_increase(
        &self,
        values: Vec<(String, NumberInput)>,
    ) -> Result<Vec<(String, String)>, Error>;
}

pub struct StorageService {
    math: Arc<dyn crate::math::MathOperations>,
    cache: laravel::cache::Repository,
    ttl: Option<Duration>,
}
impl StorageService {
    pub async fn forget(&self, key: &str) -> Result<bool, Error> {
        self.cache
            .delete(&format!("wallet_sg::{key}"))
            .await
            .map_err(Error::from_framework_transport)
    }
    pub async fn multi_get(&self, keys: &[String]) -> Result<Vec<(String, String)>, Error> {
        let keys: indexmap::IndexSet<_> = keys.iter().collect();
        let prefixed: Vec<_> = keys.iter().map(|key| format!("wallet_sg::{key}")).collect();
        let values = if let [key] = prefixed.as_slice() {
            vec![
                self.cache
                    .get::<String>(key)
                    .await
                    .map_err(Error::from_framework_transport)?,
            ]
        } else {
            self.cache
                .many::<String>(&prefixed)
                .await
                .map_err(Error::from_framework_transport)?
        };
        let mut missing = Vec::new();
        let mut results = Vec::with_capacity(keys.len());
        for (key, value) in keys.into_iter().zip(values) {
            match value {
                Some(value) => results.push((key.clone(), self.math.round(value.into(), 0)?)),
                None => missing.push(key.clone()),
            }
        }
        if !missing.is_empty() {
            return Err(Error::missing_records(missing));
        }
        Ok(results)
    }
    pub async fn multi_increase(
        &self,
        values: Vec<(String, NumberInput)>,
    ) -> Result<Vec<(String, String)>, Error> {
        let values: indexmap::IndexMap<_, _> = values.into_iter().collect();
        let keys: Vec<_> = values.keys().cloned().collect();
        let current = self.multi_get(&keys).await?;
        let updated = current
            .into_iter()
            .map(|(key, current)| {
                let added = self.math.add(current.into(), values[&key].clone(), None)?;
                Ok((key, self.math.round(added.into(), 0)?))
            })
            .collect::<Result<Vec<_>, Error>>()?;
        self.multi_sync(
            updated
                .iter()
                .map(|(key, value)| (key.clone(), value.clone().into()))
                .collect(),
        )
        .await?;
        Ok(updated)
    }
    pub fn new(
        math: Arc<dyn crate::math::MathOperations>,
        cache: laravel::cache::Repository,
        ttl: impl Into<Option<Duration>>,
    ) -> Self {
        Self {
            math,
            cache,
            ttl: ttl.into(),
        }
    }
    pub async fn sync(&self, key: &str, value: impl Into<NumberInput>) -> Result<bool, Error> {
        self.multi_sync(vec![(key.to_owned(), value.into())]).await
    }
    pub async fn get(&self, key: &str) -> Result<String, Error> {
        Ok(self
            .multi_get(&[key.to_owned()])
            .await?
            .pop()
            .expect("one requested cache key produces one value")
            .1)
    }
    /// Clear the entire backing store, including unrelated cache keys.
    ///
    /// Redis clears the selected logical database regardless of key prefixes.
    /// Restrict this operation to maintenance on an isolated balance store.
    /// Use [`Self::forget`] with a wallet UUID for scoped eviction.
    pub async fn flush(&self) -> Result<bool, Error> {
        self.cache
            .clear_with_result()
            .await
            .map_err(Error::from_framework_transport)
    }
    pub async fn multi_sync(&self, values: Vec<(String, NumberInput)>) -> Result<bool, Error> {
        let values: Vec<_> = values
            .into_iter()
            .map(|(key, value)| {
                self.math
                    .round(value, 0)
                    .map(|rounded| (format!("wallet_sg::{key}"), rounded))
            })
            .collect::<Result<_, _>>()?;
        let stored = match self.ttl {
            None => {
                if let [(key, value)] = values.as_slice() {
                    self.cache.forever(key, value).await
                } else {
                    self.cache.forever_many(values).await
                }
            }
            Some(ttl) => {
                if let [(key, value)] = values.as_slice() {
                    self.cache.put_with_result(key, value, ttl).await
                } else {
                    self.cache.put_many_with_result(values, ttl).await
                }
            }
        };
        stored.map_err(Error::from_framework_transport)
    }
    pub async fn increase(
        &self,
        key: &str,
        value: impl Into<NumberInput>,
    ) -> Result<String, Error> {
        Ok(self
            .multi_increase(vec![(key.to_owned(), value.into())])
            .await?
            .pop()
            .expect("one increment produces one value")
            .1)
    }
}

#[async_trait::async_trait]
impl StorageOperations for StorageService {
    async fn sync(&self, key: &str, value: NumberInput) -> Result<bool, Error> {
        StorageService::sync(self, key, value).await
    }
    async fn get(&self, key: &str) -> Result<String, Error> {
        StorageService::get(self, key).await
    }
    async fn forget(&self, key: &str) -> Result<bool, Error> {
        StorageService::forget(self, key).await
    }
    async fn flush(&self) -> Result<bool, Error> {
        StorageService::flush(self).await
    }
    async fn multi_get(&self, keys: &[String]) -> Result<Vec<(String, String)>, Error> {
        StorageService::multi_get(self, keys).await
    }
    async fn multi_sync(&self, values: Vec<(String, NumberInput)>) -> Result<bool, Error> {
        StorageService::multi_sync(self, values).await
    }
    async fn increase(&self, key: &str, value: NumberInput) -> Result<String, Error> {
        StorageService::increase(self, key, value).await
    }
    async fn multi_increase(
        &self,
        values: Vec<(String, NumberInput)>,
    ) -> Result<Vec<(String, String)>, Error> {
        StorageService::multi_increase(self, values).await
    }
}

/// Storage updates protected by the configured wallet lock backend.
pub struct StorageServiceLockDecorator {
    storage: Arc<dyn StorageOperations>,
    locks: Arc<crate::lock::LockService>,
    math: Arc<dyn crate::math::MathOperations>,
    state: Option<Arc<dyn crate::balance_state::BalanceState>>,
}
impl StorageServiceLockDecorator {
    pub fn new(
        storage: Arc<dyn StorageOperations>,
        locks: Arc<crate::lock::LockService>,
        math: Arc<dyn crate::math::MathOperations>,
    ) -> Self {
        Self {
            storage,
            locks,
            math,
            state: None,
        }
    }
    pub fn with_state(mut self, state: Arc<dyn crate::balance_state::BalanceState>) -> Self {
        self.state = Some(state);
        self
    }
    pub async fn sync(&self, key: &str, value: impl Into<NumberInput>) -> Result<bool, Error> {
        self.storage.sync(key, value.into()).await
    }
    pub async fn get(&self, key: &str) -> Result<String, Error> {
        self.multi_get(&[key.to_owned()])
            .await?
            .into_iter()
            .next()
            .map(|(_, value)| value)
            .ok_or_else(|| Error::missing_records(vec![key.to_owned()]))
    }
    /// Clear the entire backing store, including unrelated cache keys.
    ///
    /// Redis clears the selected logical database regardless of key prefixes.
    /// Restrict this operation to maintenance on an isolated balance store.
    /// Use [`Self::forget`] with a wallet UUID for scoped eviction.
    pub async fn flush(&self) -> Result<bool, Error> {
        self.storage.flush().await
    }
    pub async fn forget(&self, key: &str) -> Result<bool, Error> {
        self.storage.forget(key).await
    }
    pub async fn multi_get(&self, keys: &[String]) -> Result<Vec<(String, String)>, Error> {
        let Some(state) = &self.state else {
            return self.storage.multi_get(keys).await;
        };
        let mut found = indexmap::IndexMap::new();
        let mut missing = Vec::new();
        for key in keys {
            if let Some(value) = state.get(key).await? {
                found.insert(key.clone(), value);
            } else {
                missing.push(key.clone());
            }
        }
        if !missing.is_empty() {
            for (key, value) in self.storage.multi_get(&missing).await? {
                found.insert(key, value);
            }
        }
        Ok(found.into_iter().collect())
    }
    pub async fn multi_sync(&self, values: Vec<(String, NumberInput)>) -> Result<bool, Error> {
        self.storage.multi_sync(values).await
    }
    pub async fn increase(
        &self,
        key: &str,
        value: impl Into<NumberInput>,
    ) -> Result<String, Error> {
        Ok(self
            .multi_increase(vec![(key.to_owned(), value.into())])
            .await?
            .remove(0)
            .1)
    }
    async fn with_locks<T, F>(&self, keys: &[String], callback: F) -> Result<T, Error>
    where
        F: AsyncFnOnce() -> Result<T, Error>,
    {
        if let Some((key, rest)) = keys.split_first() {
            self.locks
                .block(key, async || {
                    Box::pin(self.with_locks(rest, callback)).await
                })
                .await
        } else {
            callback().await
        }
    }
    pub async fn multi_increase(
        &self,
        values: Vec<(String, NumberInput)>,
    ) -> Result<Vec<(String, String)>, Error> {
        let values: indexmap::IndexMap<_, _> = values.into_iter().collect();
        let mut keys = values.keys().cloned().collect::<Vec<_>>();
        keys.sort();
        self.with_locks(&keys, async || {
            let current = self
                .multi_get(&values.keys().cloned().collect::<Vec<_>>())
                .await?;
            let mut result = Vec::with_capacity(current.len());
            for (key, value) in current {
                let delta = values
                    .get(&key)
                    .ok_or_else(|| Error::missing_records(vec![key.clone()]))?;
                let amount = self
                    .math
                    .round(self.math.add(value.into(), delta.clone(), None)?.into(), 0)?;
                result.push((key, amount));
            }
            self.multi_sync(
                result
                    .iter()
                    .map(|(key, amount)| (key.clone(), amount.clone().into()))
                    .collect(),
            )
            .await?;
            Ok(result)
        })
        .await
    }
}

#[async_trait::async_trait]
impl StorageOperations for StorageServiceLockDecorator {
    async fn sync(&self, key: &str, value: NumberInput) -> Result<bool, Error> {
        Self::sync(self, key, value).await
    }
    async fn get(&self, key: &str) -> Result<String, Error> {
        Self::get(self, key).await
    }
    async fn forget(&self, key: &str) -> Result<bool, Error> {
        Self::forget(self, key).await
    }
    async fn flush(&self) -> Result<bool, Error> {
        Self::flush(self).await
    }
    async fn multi_get(&self, keys: &[String]) -> Result<Vec<(String, String)>, Error> {
        Self::multi_get(self, keys).await
    }
    async fn multi_sync(&self, values: Vec<(String, NumberInput)>) -> Result<bool, Error> {
        Self::multi_sync(self, values).await
    }
    async fn publish(&self, values: Vec<(String, NumberInput)>) -> Result<Vec<String>, Error> {
        let mut keys: Vec<_> = values.iter().map(|(key, _)| key.clone()).collect();
        keys.sort_unstable();
        self.with_locks(&keys, async || {
            // Preserve multi_get's state-hit-first order without reading the
            // cache again after SQL has already written the new balances.
            let mut found = Vec::with_capacity(values.len());
            let mut missing = Vec::new();
            for (key, value) in values {
                if let Some(state) = &self.state
                    && state.get(&key).await?.is_some()
                {
                    found.push((key, value));
                } else {
                    missing.push((key, value));
                }
            }
            found.extend(missing);
            self.storage.publish(found).await
        })
        .await
    }
    async fn increase(&self, key: &str, value: NumberInput) -> Result<String, Error> {
        Self::increase(self, key, value).await
    }
    async fn multi_increase(
        &self,
        values: Vec<(String, NumberInput)>,
    ) -> Result<Vec<(String, String)>, Error> {
        Self::multi_increase(self, values).await
    }
}
