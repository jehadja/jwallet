//! Replaceable financial preparation and consistency policies with explicit defaults.
use crate::{
    Error, NumberInput,
    models::{TransactionType, Wallet, WalletTarget},
    transfer::{TransferExtra, TransferOption, TransferStatus},
    transform::TransactionDto,
    wallet::WalletService,
};
use std::sync::Arc;

/// Original operation actor and exact amount at the potential-check boundary.
pub struct PotentialRequest<'a> {
    pub actor: WalletTarget<'a>,
    pub amount: &'a str,
    pub allow_zero: bool,
}

pub struct TransactionRequest<'a> {
    /// Original operation actor; independent of the selected balance wallet.
    pub actor: WalletTarget<'a>,
    pub wallet: &'a Wallet,
    pub amount: String,
    pub kind: TransactionType,
    pub option: TransferOption,
}
pub struct TransferRequest<'a> {
    pub from: WalletTarget<'a>,
    pub to: WalletTarget<'a>,
    /// Present for the source's transferExtraLazy call; absent for transferLazy.
    pub wallets: Option<(Arc<Wallet>, Arc<Wallet>)>,
    pub status: TransferStatus,
    pub amount: NumberInput,
    pub extra: Option<TransferExtra>,
}
pub struct PreparedTransfer {
    pub from: Arc<Wallet>,
    pub to: Arc<Wallet>,
    pub withdraw: TransactionDto,
    pub deposit: TransactionDto,
    pub discount: i64,
    pub fee: String,
    pub status: TransferStatus,
    pub uuid: Option<String>,
    pub extra: Option<crate::Metadata>,
}

/// Read-only default-operation access without resolving a second policy or
/// exposing a recursive wallet operation to a configured strategy.
pub struct PreparationContext<'a> {
    service: &'a WalletService,
    math: &'a dyn crate::math::MathOperations,
}
impl<'a> PreparationContext<'a> {
    pub fn new(service: &'a WalletService, math: &'a dyn crate::math::MathOperations) -> Self {
        Self { service, math }
    }
    pub fn math(&self) -> &dyn crate::math::MathOperations {
        self.math
    }
    pub async fn default_transaction(
        &self,
        request: TransactionRequest<'_>,
    ) -> Result<TransactionDto, Error> {
        self.service.prepare_leg_default(request).await
    }
    pub async fn default_transfer(
        &self,
        request: TransferRequest<'_>,
    ) -> Result<PreparedTransfer, Error> {
        let (sender, receiver) = match request.wallets {
            Some(wallets) => wallets,
            None => {
                let cast = laravel::resolve::<dyn crate::cast::WalletCast>()
                    .await
                    .map_err(Error::from_framework_transport)?;
                (
                    cast.get_wallet(request.from, true).await?,
                    cast.get_wallet(request.to, true).await?,
                )
            }
        };
        self.service
            .prepare_transfer_default(
                (request.from, sender),
                (request.to, receiver),
                request.status,
                request.amount,
                request.extra,
            )
            .await
    }
    pub fn default_check_positive(&self, amount: &str) -> Result<(), Error> {
        self.service.check_positive_default(amount)
    }
    pub async fn default_check_potential(
        &self,
        wallet: &Wallet,
        amount: &str,
        allow_zero: bool,
    ) -> Result<(), Error> {
        self.service
            .check_potential_default(wallet, amount, allow_zero)
            .await
    }
    pub async fn default_check_potential_for(
        &self,
        request: PotentialRequest<'_>,
    ) -> Result<(), Error> {
        self.service
            .check_potential_for_default(request.actor, request.amount, request.allow_zero)
            .await
    }
    pub fn default_can_withdraw(
        &self,
        balance: NumberInput,
        amount: NumberInput,
        allow_zero: bool,
    ) -> Result<bool, Error> {
        if allow_zero && self.math.compare(amount.clone(), 0.into())? == 0 {
            return Ok(true);
        }
        Ok(self.math.compare(balance, amount)? >= 0)
    }
    pub async fn default_check_transfers(
        &self,
        transfers: &[PreparedTransfer],
    ) -> Result<(), Error> {
        self.service.check_transfers_default(transfers).await
    }
}
#[async_trait::async_trait]
pub trait WalletPreparation: Send + Sync {
    async fn transaction(
        &self,
        context: &PreparationContext<'_>,
        request: TransactionRequest<'_>,
    ) -> Result<TransactionDto, Error> {
        context.default_transaction(request).await
    }
    async fn transfer(
        &self,
        context: &PreparationContext<'_>,
        request: TransferRequest<'_>,
    ) -> Result<PreparedTransfer, Error> {
        context.default_transfer(request).await
    }
}
#[derive(Default)]
pub struct DefaultPreparation;
#[async_trait::async_trait]
impl WalletPreparation for DefaultPreparation {}

#[async_trait::async_trait]
pub trait ConsistencyPolicy: Send + Sync {
    /// Opt in to PHP's fractional minor-unit postings. These can round differently
    /// when applied separately and when reconciling the confirmed ledger.
    fn allow_fractional_minor_units(&self) -> bool {
        false
    }
    fn check_positive(&self, context: &PreparationContext<'_>, amount: &str) -> Result<(), Error> {
        context.default_check_positive(amount)
    }
    async fn check_potential(
        &self,
        context: &PreparationContext<'_>,
        request: PotentialRequest<'_>,
    ) -> Result<(), Error> {
        context.default_check_potential_for(request).await
    }
    fn can_withdraw(
        &self,
        context: &PreparationContext<'_>,
        balance: NumberInput,
        amount: NumberInput,
        allow_zero: bool,
    ) -> Result<bool, Error> {
        context.default_can_withdraw(balance, amount, allow_zero)
    }
    async fn check_transfers(
        &self,
        context: &PreparationContext<'_>,
        transfers: &[PreparedTransfer],
    ) -> Result<(), Error> {
        context.default_check_transfers(transfers).await
    }
}
#[derive(Default)]
pub struct DefaultConsistency;
#[async_trait::async_trait]
impl ConsistencyPolicy for DefaultConsistency {}
