//! Configurable columns projected when a batch of wallet balances is committed.
use crate::{Error, models::Wallet, records::Attributes};
use std::sync::Arc;
#[async_trait::async_trait]
pub trait WalletBatchProjector: Send + Sync {
    async fn project(
        &self,
        balances: &[(i64, String)],
        wallets: &[(i64, Arc<Wallet>)],
    ) -> Result<Vec<(i64, Attributes)>, Error>;
}
#[derive(Default)]
pub struct DefaultWalletBatchProjector;
#[async_trait::async_trait]
impl WalletBatchProjector for DefaultWalletBatchProjector {
    async fn project(
        &self,
        _balances: &[(i64, String)],
        _wallets: &[(i64, Arc<Wallet>)],
    ) -> Result<Vec<(i64, Attributes)>, Error> {
        Ok(vec![])
    }
}
