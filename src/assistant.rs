//! Configurable operation preparation shared by transaction, transfer and checkout consumers.
use crate::{
    Error, Metadata,
    basket::BasketContract,
    cast::WalletCast,
    math::MathOperations,
    models::{Wallet, WalletTarget},
    product::Product,
    transform::{TransactionDtoContract, TransferDtoContract},
};
use indexmap::IndexMap;
use std::sync::Arc;

/// Ordered source map plus each actual first selection used by native preparation.
/// `per_input` preserves context when distinct inputs share a selected key. It
/// does not determine dedup membership and never substitutes for the original actor.
pub struct WalletSelection {
    pub wallets: Vec<(i64, Arc<Wallet>)>,
    pub per_input: Vec<Arc<Wallet>>,
}
impl WalletSelection {
    pub(crate) fn require_inputs(&self, inputs: usize) -> Result<(), Error> {
        if self.per_input.len() != inputs {
            return Err(Error::runtime(
                "Operation assistant returned an invalid per-input wallet context count",
            ));
        }
        Ok(())
    }
}
/// A borrowed actual DTO, with no downcast or copied amount/metadata snapshot.
#[derive(Clone, Copy)]
pub enum OperationDto<'a> {
    Transaction(&'a dyn TransactionDtoContract),
    Transfer(&'a dyn TransferDtoContract),
}
impl OperationDto<'_> {
    fn uuid(&self) -> &str {
        match self {
            Self::Transaction(value) => value.uuid(),
            Self::Transfer(value) => value.uuid(),
        }
    }
}
#[async_trait::async_trait]
pub trait OperationAssistant: Send + Sync {
    async fn wallets(&self, objects: &[WalletTarget<'_>]) -> Result<WalletSelection, Error>;
    fn uuids(&self, objects: &[OperationDto<'_>]) -> Result<Vec<String>, Error>;
    fn sums(&self, objects: &[&dyn TransactionDtoContract]) -> Result<Vec<(i64, String)>, Error>;
    fn meta(
        &self,
        basket: &dyn BasketContract,
        product: &dyn Product,
    ) -> Result<Option<Metadata>, Error>;
}
pub struct DefaultOperationAssistant {
    cast: Arc<dyn WalletCast>,
    math: Arc<dyn MathOperations>,
}
impl DefaultOperationAssistant {
    pub fn new(cast: Arc<dyn WalletCast>, math: Arc<dyn MathOperations>) -> Self {
        Self { cast, math }
    }
}
#[async_trait::async_trait]
impl OperationAssistant for DefaultOperationAssistant {
    async fn wallets(&self, objects: &[WalletTarget<'_>]) -> Result<WalletSelection, Error> {
        let mut wallets = IndexMap::new();
        let mut per_input = Vec::with_capacity(objects.len());
        for object in objects {
            let wallet = self.cast.get_wallet(*object, true).await?;
            let key = crate::persistence::integer_key(wallet.key().as_ref())?;
            per_input.push(wallet.clone());
            wallets.insert(key, wallet);
        }
        Ok(WalletSelection {
            wallets: wallets.into_iter().collect(),
            per_input,
        })
    }
    fn uuids(&self, objects: &[OperationDto<'_>]) -> Result<Vec<String>, Error> {
        Ok(objects
            .iter()
            .map(|object| object.uuid().to_owned())
            .collect())
    }
    fn sums(&self, objects: &[&dyn TransactionDtoContract]) -> Result<Vec<(i64, String)>, Error> {
        let mut sums: IndexMap<i64, String> = IndexMap::new();
        for object in objects {
            if object.confirmed() {
                let total = sums.entry(object.wallet_id()).or_insert_with(|| "0".into());
                *total = self
                    .math
                    .add(total.clone().into(), object.amount().clone(), None)?;
            }
        }
        let mut nonzero = Vec::with_capacity(sums.len());
        for (key, total) in sums {
            if self.math.compare(total.clone().into(), 0.into())? != 0 {
                nonzero.push((key, total));
            }
        }
        Ok(nonzero)
    }
    fn meta(
        &self,
        basket: &dyn BasketContract,
        product: &dyn Product,
    ) -> Result<Option<Metadata>, Error> {
        crate::payment::payment_meta(basket.meta(), product.meta_product())
    }
}
