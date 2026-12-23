use super::*;
use std::sync::Arc;
impl Wallet {
    pub async fn transfers(&self) -> Result<super::TransferQuery, crate::Error> {
        laravel::resolve::<crate::wallet::WalletService>()
            .await
            .map_err(crate::Error::from_framework_transport)?
            .transfer_query_for(WalletTarget::Wallet(self), false)
            .await
    }
    pub async fn received_transfers(&self) -> Result<super::TransferQuery, crate::Error> {
        laravel::resolve::<crate::wallet::WalletService>()
            .await
            .map_err(crate::Error::from_framework_transport)?
            .transfer_query_for(WalletTarget::Wallet(self), true)
            .await
    }

    /// Check an exact minor-unit withdrawal without writing money movements.
    pub async fn can_withdraw(
        &self,
        amount: impl Into<crate::MinorAmount>,
        allow_zero: bool,
    ) -> Result<bool, crate::Error> {
        laravel::resolve::<crate::wallet::WalletService>()
            .await
            .map_err(crate::Error::from_framework_transport)?
            .wallet_can_withdraw(self, amount.into(), allow_zero)
            .await
    }
    /// Check a fractional-unit withdrawal using the selected conversion scale.
    pub async fn can_withdraw_float(
        &self,
        amount: impl Into<crate::NumberInput>,
    ) -> Result<bool, crate::Error> {
        laravel::resolve::<crate::wallet::WalletService>()
            .await
            .map_err(crate::Error::from_framework_transport)?
            .wallet_can_withdraw_float(self, amount.into())
            .await
    }
    pub async fn deposit_float(
        &self,
        amount: impl Into<crate::NumberInput>,
        meta: Option<crate::Metadata>,
        confirmed: bool,
    ) -> Result<Arc<Transaction>, crate::Error> {
        laravel::resolve::<crate::wallet::WalletService>()
            .await
            .map_err(crate::Error::from_framework_transport)?
            .wallet_deposit_float(self, amount.into(), meta, confirmed)
            .await
    }
    pub async fn withdraw_float(
        &self,
        amount: impl Into<crate::NumberInput>,
        meta: Option<crate::Metadata>,
        confirmed: bool,
    ) -> Result<Arc<Transaction>, crate::Error> {
        laravel::resolve::<crate::wallet::WalletService>()
            .await
            .map_err(crate::Error::from_framework_transport)?
            .wallet_withdraw_float(self, amount.into(), meta, confirmed)
            .await
    }
    pub async fn force_withdraw_float(
        &self,
        amount: impl Into<crate::NumberInput>,
        meta: Option<crate::Metadata>,
        confirmed: bool,
    ) -> Result<Arc<Transaction>, crate::Error> {
        laravel::resolve::<crate::wallet::WalletService>()
            .await
            .map_err(crate::Error::from_framework_transport)?
            .wallet_force_withdraw_float(self, amount.into(), meta, confirmed)
            .await
    }
    pub async fn transfer(
        &self,
        to: WalletTarget<'_>,
        amount: impl Into<crate::MinorAmount>,
        extra: Option<crate::transfer::TransferExtra>,
    ) -> Result<Arc<Transfer>, crate::Error> {
        laravel::resolve::<crate::wallet::WalletService>()
            .await
            .map_err(crate::Error::from_framework_transport)?
            .transfer(WalletTarget::Wallet(self), to, amount, extra)
            .await
    }
    pub async fn safe_transfer(
        &self,
        to: WalletTarget<'_>,
        amount: impl Into<crate::MinorAmount>,
        extra: Option<crate::transfer::TransferExtra>,
    ) -> Result<Option<Arc<Transfer>>, crate::Error> {
        laravel::resolve::<crate::wallet::WalletService>()
            .await
            .map_err(crate::Error::from_framework_transport)?
            .safe_transfer(WalletTarget::Wallet(self), to, amount, extra)
            .await
    }
    pub async fn force_transfer(
        &self,
        to: WalletTarget<'_>,
        amount: impl Into<crate::MinorAmount>,
        extra: Option<crate::transfer::TransferExtra>,
    ) -> Result<Arc<Transfer>, crate::Error> {
        laravel::resolve::<crate::wallet::WalletService>()
            .await
            .map_err(crate::Error::from_framework_transport)?
            .force_transfer(WalletTarget::Wallet(self), to, amount, extra)
            .await
    }
    pub async fn transfer_float(
        &self,
        to: WalletTarget<'_>,
        amount: impl Into<crate::NumberInput>,
        extra: Option<crate::transfer::TransferExtra>,
    ) -> Result<Arc<Transfer>, crate::Error> {
        laravel::resolve::<crate::wallet::WalletService>()
            .await
            .map_err(crate::Error::from_framework_transport)?
            .transfer_float(WalletTarget::Wallet(self), to, amount, extra)
            .await
    }
    pub async fn safe_transfer_float(
        &self,
        to: WalletTarget<'_>,
        amount: impl Into<crate::NumberInput>,
        extra: Option<crate::transfer::TransferExtra>,
    ) -> Result<Option<Arc<Transfer>>, crate::Error> {
        laravel::resolve::<crate::wallet::WalletService>()
            .await
            .map_err(crate::Error::from_framework_transport)?
            .safe_transfer_float(WalletTarget::Wallet(self), to, amount, extra)
            .await
    }
    pub async fn force_transfer_float(
        &self,
        to: WalletTarget<'_>,
        amount: impl Into<crate::NumberInput>,
        extra: Option<crate::transfer::TransferExtra>,
    ) -> Result<Arc<Transfer>, crate::Error> {
        laravel::resolve::<crate::wallet::WalletService>()
            .await
            .map_err(crate::Error::from_framework_transport)?
            .force_transfer_float(WalletTarget::Wallet(self), to, amount, extra)
            .await
    }
}

impl Wallet {
    pub(crate) fn discount_capability(&self) -> Option<&dyn crate::product::Discount> {
        self._record.discount()
    }
    pub(crate) fn taxable_capability(&self) -> Option<&dyn crate::product::Taxable> {
        self._record.taxable()
    }
    pub(crate) fn minimal_taxable_capability(&self) -> Option<&dyn crate::product::MinimalTaxable> {
        self._record.minimal_taxable()
    }
    pub(crate) fn maximal_taxable_capability(&self) -> Option<&dyn crate::product::MaximalTaxable> {
        self._record.maximal_taxable()
    }
    pub(crate) fn merchant_fee_deductible_capability(
        &self,
    ) -> Option<&dyn crate::product::MerchantFeeDeductible> {
        self._record.merchant_fee_deductible()
    }
}
