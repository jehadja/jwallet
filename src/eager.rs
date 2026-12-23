//! Configurable eager loading retains actual model and wallet instances.
use crate::{
    Error, basket::BasketContract, cast::WalletCast, product::Customer,
    repository::WalletModelRepository,
};
use std::sync::Arc;
#[async_trait::async_trait]
pub trait EagerLoader: Send + Sync {
    async fn load_wallets(
        &self,
        customer: &dyn Customer,
        basket: &dyn BasketContract,
    ) -> Result<(), Error>;
}
pub struct EagerLoaderService {
    cast: Arc<dyn WalletCast>,
    repository: Arc<dyn WalletModelRepository>,
}
impl EagerLoaderService {
    pub fn new(cast: Arc<dyn WalletCast>, repository: Arc<dyn WalletModelRepository>) -> Self {
        Self { cast, repository }
    }
    pub async fn load_wallets(
        &self,
        customer: &dyn Customer,
        basket: &dyn BasketContract,
    ) -> Result<(), Error> {
        <Self as EagerLoader>::load_wallets(self, customer, basket).await
    }
}
#[async_trait::async_trait]
impl EagerLoader for EagerLoaderService {
    async fn load_wallets(
        &self,
        _customer: &dyn Customer,
        basket: &dyn BasketContract,
    ) -> Result<(), Error> {
        let items = basket.items();
        let mut groups: indexmap::IndexMap<
            String,
            Vec<(
                &dyn crate::product::Product,
                Option<crate::state::WalletKey>,
            )>,
        > = indexmap::IndexMap::new();
        for (_, entry) in &items {
            if entry.receiving().is_some() {
                continue;
            }
            let product = entry.product();
            let model = self
                .cast
                .get_model(crate::cast::ModelInput::product(product))?;
            if model.wallet_relation_loaded()? {
                continue;
            }
            let kind = model.morph_kind()?;
            let key = model.key()?;
            groups.entry(kind).or_default().push((product, key));
        }
        for (kind, products) in groups {
            let keys: indexmap::IndexSet<_> =
                products.iter().filter_map(|(_, key)| key.clone()).collect();
            let wallets = self
                .repository
                .find_default_all(&kind, &keys.into_iter().collect::<Vec<_>>())
                .await?;
            for (product, key) in products {
                if let Some(found) = wallets
                    .iter()
                    .find(|wallet| wallet.holder_key().as_ref() == key.as_ref())
                {
                    self.cast
                        .get_model(crate::cast::ModelInput::product(product))?
                        .set_wallet_relation(found.clone())?;
                }
            }
        }
        Ok(())
    }
}
