//! Host-declared native loaders for polymorphic wallet relations.
use super::{PayableModel, PayableModelResolver};
use crate::{Error, state::WalletKey};
use std::{
    collections::HashMap,
    future::Future,
    pin::Pin,
    sync::{Arc, RwLock},
};
type LoadResult = Result<Option<Arc<dyn PayableModel>>, Error>;
type LoadFuture = Pin<Box<dyn Future<Output = LoadResult> + Send>>;
type Loader = Arc<dyn Fn(WalletKey) -> LoadFuture + Send + Sync>;

/// Per-application morph identifiers map to actual typed host-model queries.
/// Register native class identifiers or aliases explicitly; Rust performs no
/// runtime class lookup. Re-registering a kind replaces its prior loader.
#[derive(Default)]
pub struct PayableModelRegistry {
    loaders: RwLock<HashMap<String, Loader>>,
}
impl PayableModelRegistry {
    pub fn register<T, F, Fut>(&self, kind: impl Into<String>, loader: F)
    where
        T: PayableModel,
        F: Fn(WalletKey) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = Result<Option<Arc<T>>, Error>> + Send + 'static,
    {
        let loader: Loader = Arc::new(move |key| {
            let result = loader(key);
            Box::pin(async move {
                result
                    .await
                    .map(|model| model.map(|actual| actual as Arc<dyn PayableModel>))
            })
        });
        let kind = kind.into();
        let previous = {
            self.loaders
                .write()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .insert(kind, loader)
        };
        drop(previous);
    }
}
#[async_trait::async_trait]
impl PayableModelResolver for PayableModelRegistry {
    async fn load(&self, kind: &str, key: &WalletKey) -> LoadResult {
        let loader = {
            self.loaders
                .read()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .get(kind)
                .cloned()
        }
        .ok_or_else(|| {
            Error::from_parts(
                crate::ErrorKind::ModelNotRegistered,
                format!("No native model loader is registered for `{kind}`"),
                "0",
                crate::ErrorOrigin::Infrastructure,
                None,
            )
        })?;
        loader(key.clone()).await
    }
}
