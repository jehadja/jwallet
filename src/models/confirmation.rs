use super::*;
impl Wallet {
    pub async fn confirm(&self, transaction: &Transaction) -> Result<bool, crate::Error> {
        laravel::resolve::<crate::wallet::WalletService>()
            .await
            .map_err(crate::Error::from_framework_transport)?
            .wallet_confirm(self, transaction)
            .await
    }
    pub async fn safe_confirm(&self, transaction: &Transaction) -> Result<bool, crate::Error> {
        laravel::resolve::<crate::wallet::WalletService>()
            .await
            .map_err(crate::Error::from_framework_transport)?
            .wallet_safe_confirm(self, transaction)
            .await
    }
    pub async fn force_confirm(&self, transaction: &Transaction) -> Result<bool, crate::Error> {
        laravel::resolve::<crate::wallet::WalletService>()
            .await
            .map_err(crate::Error::from_framework_transport)?
            .wallet_force_confirm(self, transaction)
            .await
    }
    pub async fn reset_confirm(&self, transaction: &Transaction) -> Result<bool, crate::Error> {
        laravel::resolve::<crate::wallet::WalletService>()
            .await
            .map_err(crate::Error::from_framework_transport)?
            .wallet_reset_confirm(self, transaction)
            .await
    }
    pub async fn safe_reset_confirm(
        &self,
        transaction: &Transaction,
    ) -> Result<bool, crate::Error> {
        laravel::resolve::<crate::wallet::WalletService>()
            .await
            .map_err(crate::Error::from_framework_transport)?
            .wallet_safe_reset_confirm(self, transaction)
            .await
    }
}
