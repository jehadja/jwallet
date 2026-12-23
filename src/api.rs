//! Ordered native batch commands with exact fractional construction.
use crate::{
    Error, Metadata, NumberInput,
    models::{Transaction, TransactionType, Transfer, WalletTarget},
    transfer::TransferExtra,
};
use std::sync::Arc;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AmountUnit {
    Minor,
    Fractional,
}

/// Source raw queries retain their int/float/text input even in minor-unit mode.
pub struct TransactionCommand<'a> {
    pub kind: TransactionType,
    pub target: WalletTarget<'a>,
    pub amount: NumberInput,
    pub unit: AmountUnit,
    pub meta: Option<Metadata>,
    pub confirmed: bool,
    pub uuid: Option<String>,
}
impl<'a> TransactionCommand<'a> {
    /// Source fractional queries resolve scale/format during construction, before apply.
    pub async fn fractional(
        kind: TransactionType,
        target: WalletTarget<'a>,
        amount: impl Into<NumberInput>,
        meta: Option<Metadata>,
        confirmed: bool,
        uuid: Option<String>,
    ) -> Result<Self, Error> {
        let wallet = laravel::resolve::<dyn crate::cast::WalletCast>()
            .await
            .map_err(Error::from_framework_transport)?
            .get_wallet(target, true)
            .await?;
        let amount = laravel::resolve::<dyn crate::formatter::FormatterOperations>()
            .await
            .map_err(Error::from_framework_transport)?
            .int_value(amount.into(), wallet.decimal_places())?;
        Ok(Self {
            kind,
            target,
            amount: amount.into(),
            unit: AmountUnit::Minor,
            meta,
            confirmed,
            uuid,
        })
    }
}

pub struct TransferCommand<'a> {
    pub from: WalletTarget<'a>,
    pub to: WalletTarget<'a>,
    pub amount: NumberInput,
    pub unit: AmountUnit,
    pub extra: Option<TransferExtra>,
}
impl<'a> TransferCommand<'a> {
    pub async fn fractional(
        from: WalletTarget<'a>,
        to: WalletTarget<'a>,
        amount: impl Into<NumberInput>,
        extra: Option<TransferExtra>,
    ) -> Result<Self, Error> {
        let wallet = laravel::resolve::<dyn crate::cast::WalletCast>()
            .await
            .map_err(Error::from_framework_transport)?
            .get_wallet(from, true)
            .await?;
        let amount = laravel::resolve::<dyn crate::formatter::FormatterOperations>()
            .await
            .map_err(Error::from_framework_transport)?
            .int_value(amount.into(), wallet.decimal_places())?;
        Ok(Self {
            from,
            to,
            amount: amount.into(),
            unit: AmountUnit::Minor,
            extra,
        })
    }
}

#[derive(Default)]
pub struct TransactionQueryHandler;
impl TransactionQueryHandler {
    /// Check cumulative debits against balance and credit under the wallet locks.
    pub async fn apply_checked(
        &self,
        queries: Vec<TransactionCommand<'_>>,
    ) -> Result<Vec<(String, Arc<Transaction>)>, Error> {
        laravel::resolve::<crate::wallet::WalletService>()
            .await
            .map_err(Error::from_framework_transport)?
            .transaction_commands(queries, true)
            .await
    }
    /// Apply a checked batch. Use [`Self::force_apply`] for explicitly authorized overdrafts.
    pub async fn apply(
        &self,
        queries: Vec<TransactionCommand<'_>>,
    ) -> Result<Vec<(String, Arc<Transaction>)>, Error> {
        self.apply_checked(queries).await
    }
    /// Apply a trusted batch without a funds check. Amount validation still applies.
    pub async fn force_apply(
        &self,
        queries: Vec<TransactionCommand<'_>>,
    ) -> Result<Vec<(String, Arc<Transaction>)>, Error> {
        laravel::resolve::<crate::wallet::WalletService>()
            .await
            .map_err(Error::from_framework_transport)?
            .transaction_commands(queries, false)
            .await
    }
}
#[derive(Default)]
pub struct TransferQueryHandler;
impl TransferQueryHandler {
    /// Check cumulative debits against balance and credit under the wallet locks.
    pub async fn apply_checked(
        &self,
        queries: Vec<TransferCommand<'_>>,
    ) -> Result<Vec<(String, Arc<Transfer>)>, Error> {
        laravel::resolve::<crate::wallet::WalletService>()
            .await
            .map_err(Error::from_framework_transport)?
            .transfer_commands(queries, true)
            .await
    }
    /// Compatibility with the upstream low-level handler. Overdrafts are allowed.
    /// Use [`Self::apply_checked`] for ordinary customer operations.
    pub async fn apply(
        &self,
        queries: Vec<TransferCommand<'_>>,
    ) -> Result<Vec<(String, Arc<Transfer>)>, Error> {
        self.force_apply(queries).await
    }
    /// Apply a trusted batch without a funds check. Amount validation still applies.
    pub async fn force_apply(
        &self,
        queries: Vec<TransferCommand<'_>>,
    ) -> Result<Vec<(String, Arc<Transfer>)>, Error> {
        laravel::resolve::<crate::wallet::WalletService>()
            .await
            .map_err(Error::from_framework_transport)?
            .transfer_commands(queries, false)
            .await
    }
}
