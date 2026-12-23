//! Real product capability boundaries used by basket and purchase operations.
use crate::{Error, Metadata, MinorAmount, models::WalletOwner};

/// Source Customer capability belongs to the original object before wallet casting.
pub trait Customer: Send + Sync {
    fn wallet_target(&self) -> crate::models::WalletTarget<'_>;
}

#[async_trait::async_trait]
pub trait Product: WalletOwner + std::any::Any {
    /// Expose the stock policy on the original product when it implements ProductLimited.
    fn limited(&self) -> Option<&dyn ProductLimited> {
        None
    }
    async fn amount_product(&self, customer: &dyn Customer) -> Result<MinorAmount, Error>;
    fn meta_product(&self) -> Option<Metadata>;
}
#[async_trait::async_trait]
pub trait ProductLimited: Product {
    async fn can_buy(
        &self,
        customer: &dyn Customer,
        quantity: i64,
        force: bool,
    ) -> Result<bool, Error>;
}

/// Source percentage/discount/min/max callbacks accept only native int or float.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ScalarNumber {
    Integer(i64),
    LegacyFloat(f64),
}
impl From<i32> for ScalarNumber {
    fn from(value: i32) -> Self {
        Self::Integer(i64::from(value))
    }
}
impl From<i64> for ScalarNumber {
    fn from(value: i64) -> Self {
        Self::Integer(value)
    }
}
impl From<f64> for ScalarNumber {
    fn from(value: f64) -> Self {
        Self::LegacyFloat(value)
    }
}
#[async_trait::async_trait]
pub trait Discount: Send + Sync {
    async fn personal_discount(&self, customer: &dyn Customer) -> Result<ScalarNumber, Error>;
}
#[async_trait::async_trait]
pub trait Taxable: Send + Sync {
    async fn fee_percent(&self) -> Result<ScalarNumber, Error>;
}
#[async_trait::async_trait]
pub trait MinimalTaxable: Taxable {
    async fn minimal_fee(&self) -> Result<ScalarNumber, Error>;
}
#[async_trait::async_trait]
pub trait MaximalTaxable: Taxable {
    async fn maximal_fee(&self) -> Result<ScalarNumber, Error>;
}
pub trait MerchantFeeDeductible: Taxable {}
