use super::*;
use crate::{
    ErrorKind, ErrorOrigin,
    models::{Transaction, TransactionType},
};
#[derive(Clone, Copy)]
enum Action {
    Confirm { force: bool },
    Reset,
}
impl WalletService {
    fn confirmation_error(&self, kind: ErrorKind) -> Result<Error, Error> {
        let (key, code) = match kind {
            ErrorKind::ConfirmedInvalid => ("wallet::errors.confirmed_invalid", "4"),
            ErrorKind::UnconfirmedInvalid => ("wallet::errors.unconfirmed_invalid", "8"),
            ErrorKind::WalletOwnerInvalid => ("wallet::errors.owner_invalid", "64"),
            _ => return Err(Error::runtime("Invalid confirmation validation category")),
        };
        Ok(Error::from_parts(
            kind,
            self.translate(key)?,
            code,
            ErrorOrigin::Package,
            None,
        ))
    }
    async fn confirmation(
        &self,
        actor: crate::models::WalletTarget<'_>,
        transaction: &Transaction,
        action: Action,
    ) -> Result<bool, Error> {
        Box::pin(self.confirmation_inner(actor, transaction, action)).await
    }
    async fn confirmation_inner(
        &self,
        actor: crate::models::WalletTarget<'_>,
        transaction: &Transaction,
        action: Action,
    ) -> Result<bool, Error> {
        let atomic = laravel::resolve::<crate::atomic::AtomicService>()
            .await
            .map_err(Error::from_framework_transport)?;
        atomic
            .block(actor, async || {
                if let Action::Confirm { force: false } = action {
                    if transaction.confirmed() {
                        return Err(self.confirmation_error(ErrorKind::ConfirmedInvalid)?);
                    }
                    if transaction.transaction_type() == TransactionType::Withdraw {
                        let selected = laravel::resolve::<dyn crate::cast::WalletCast>()
                            .await
                            .map_err(Error::from_framework_transport)?
                            .get_wallet(actor, true)
                            .await?;
                        self.check_potential(
                            &selected,
                            &self.math.negative(transaction.amount().into())?,
                            false,
                        )
                        .await?;
                    }
                    return self
                        .confirmation(actor, transaction, Action::Confirm { force: true })
                        .await;
                }
                crate::persistence::reload_transaction(transaction).await?;
                let confirmed = match action {
                    Action::Confirm { .. } => {
                        if transaction.confirmed() {
                            return Err(self.confirmation_error(ErrorKind::ConfirmedInvalid)?);
                        }
                        true
                    }
                    Action::Reset => {
                        if !transaction.confirmed() {
                            return Err(self.confirmation_error(ErrorKind::UnconfirmedInvalid)?);
                        }
                        false
                    }
                };
                let selected = laravel::resolve::<dyn crate::cast::WalletCast>()
                    .await
                    .map_err(Error::from_framework_transport)?
                    .get_wallet(actor, true)
                    .await?;
                if selected.key() != transaction.wallet_key() {
                    return Err(self.confirmation_error(ErrorKind::WalletOwnerInvalid)?);
                }
                let delta = if confirmed {
                    transaction.amount()
                } else {
                    self.math.negative(transaction.amount().into())?
                };
                self.apply_delta(&selected, delta).await?;
                crate::persistence::set_transaction_confirmation(
                    transaction,
                    confirmed,
                    self.clock.now()?,
                )
                .await
            })
            .await
    }
    async fn safe_confirmation(
        &self,
        actor: crate::models::WalletTarget<'_>,
        transaction: &Transaction,
        action: Action,
    ) -> Result<bool, Error> {
        match self.confirmation(actor, transaction, action).await {
            Ok(value) => Ok(value),
            Err(error)
                if matches!(action, Action::Confirm { .. })
                    && error.kind() == ErrorKind::ConfirmedInvalid =>
            {
                Ok(true)
            }
            Err(error)
                if matches!(action, Action::Reset)
                    && error.kind() == ErrorKind::UnconfirmedInvalid =>
            {
                Ok(true)
            }
            Err(error) if error.origin() == ErrorOrigin::Package => Ok(false),
            Err(error) => Err(error),
        }
    }
    pub(crate) async fn wallet_confirm(
        &self,
        wallet: &Wallet,
        transaction: &Transaction,
    ) -> Result<bool, Error> {
        self.confirmation(
            crate::models::WalletTarget::Wallet(wallet),
            transaction,
            Action::Confirm { force: false },
        )
        .await
    }
    pub async fn confirm(
        &self,
        owner: &dyn crate::models::WalletOwner,
        transaction: &Transaction,
    ) -> Result<bool, Error> {
        self.confirmation(
            crate::models::WalletTarget::Holder(owner),
            transaction,
            Action::Confirm { force: false },
        )
        .await
    }
    pub(crate) async fn wallet_force_confirm(
        &self,
        wallet: &Wallet,
        transaction: &Transaction,
    ) -> Result<bool, Error> {
        self.confirmation(
            crate::models::WalletTarget::Wallet(wallet),
            transaction,
            Action::Confirm { force: true },
        )
        .await
    }
    pub async fn force_confirm(
        &self,
        owner: &dyn crate::models::WalletOwner,
        transaction: &Transaction,
    ) -> Result<bool, Error> {
        self.confirmation(
            crate::models::WalletTarget::Holder(owner),
            transaction,
            Action::Confirm { force: true },
        )
        .await
    }
    pub(crate) async fn wallet_reset_confirm(
        &self,
        wallet: &Wallet,
        transaction: &Transaction,
    ) -> Result<bool, Error> {
        self.confirmation(
            crate::models::WalletTarget::Wallet(wallet),
            transaction,
            Action::Reset,
        )
        .await
    }
    pub async fn reset_confirm(
        &self,
        owner: &dyn crate::models::WalletOwner,
        transaction: &Transaction,
    ) -> Result<bool, Error> {
        self.confirmation(
            crate::models::WalletTarget::Holder(owner),
            transaction,
            Action::Reset,
        )
        .await
    }
    pub(crate) async fn wallet_safe_confirm(
        &self,
        wallet: &Wallet,
        transaction: &Transaction,
    ) -> Result<bool, Error> {
        self.safe_confirmation(
            crate::models::WalletTarget::Wallet(wallet),
            transaction,
            Action::Confirm { force: false },
        )
        .await
    }
    pub async fn safe_confirm(
        &self,
        owner: &dyn crate::models::WalletOwner,
        transaction: &Transaction,
    ) -> Result<bool, Error> {
        self.safe_confirmation(
            crate::models::WalletTarget::Holder(owner),
            transaction,
            Action::Confirm { force: false },
        )
        .await
    }
    pub(crate) async fn wallet_safe_reset_confirm(
        &self,
        wallet: &Wallet,
        transaction: &Transaction,
    ) -> Result<bool, Error> {
        self.safe_confirmation(
            crate::models::WalletTarget::Wallet(wallet),
            transaction,
            Action::Reset,
        )
        .await
    }
    pub async fn safe_reset_confirm(
        &self,
        owner: &dyn crate::models::WalletOwner,
        transaction: &Transaction,
    ) -> Result<bool, Error> {
        self.safe_confirmation(
            crate::models::WalletTarget::Holder(owner),
            transaction,
            Action::Reset,
        )
        .await
    }
}
