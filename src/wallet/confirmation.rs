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
                // The caller may retain a transaction across other writes or a rollback.
                // Only the refreshed owner's state can establish idempotent success.
                let original = crate::persistence::ConfirmationClaim::capture(transaction);
                let ordinary = matches!(action, Action::Confirm { force: false });
                let exists = transaction
                    .record_state()
                    .expect("transaction state")
                    .exists();
                if !exists && matches!(action, Action::Reset) && !original.confirmed {
                    return Err(self.confirmation_error(ErrorKind::UnconfirmedInvalid)?);
                }
                let fresh = if exists {
                    Some(crate::persistence::retained_transaction(transaction).await?)
                } else {
                    None
                };
                let expected = crate::persistence::ConfirmationClaim::capture(
                    fresh.as_deref().unwrap_or(transaction),
                );
                let selected = laravel::resolve::<dyn crate::cast::WalletCast>()
                    .await
                    .map_err(Error::from_framework_transport)?
                    .get_wallet(actor, true)
                    .await?;
                if selected.key() != expected.wallet
                    || expected.uuid != original.uuid
                    || (ordinary && original.wallet != expected.wallet)
                {
                    return Err(self.confirmation_error(ErrorKind::WalletOwnerInvalid)?);
                }
                if ordinary
                    && !expected.confirmed
                    && (expected.kind == TransactionType::Withdraw
                        || self
                            .math
                            .compare(expected.amount.clone().into(), 0.into())?
                            < 0)
                {
                    self.check_potential(
                        &selected,
                        &self.math.negative(expected.amount.clone().into())?,
                        false,
                    )
                    .await?;
                }
                // Refreshing a rejected instruction would silently authorize the changed
                // payment on the next attempt. The caller must explicitly reload it.
                if ordinary
                    && (expected.kind != original.kind
                        || self
                            .math
                            .compare(expected.amount.clone().into(), original.amount.into())?
                            != 0)
                {
                    return Err(Error::from_parts(
                        ErrorKind::AmountInvalid,
                        "The transaction changed since it was loaded",
                        "1",
                        ErrorOrigin::Package,
                        None,
                    ));
                }
                if let Some(fresh) = fresh {
                    crate::persistence::refresh_from_transaction(transaction, &fresh).await?;
                }
                let confirmed = matches!(action, Action::Confirm { .. });
                if expected.confirmed == confirmed {
                    return Err(self.confirmation_error(if confirmed {
                        ErrorKind::ConfirmedInvalid
                    } else {
                        ErrorKind::UnconfirmedInvalid
                    })?);
                }
                self.check_minor_text(&expected.amount)?;
                // Claim the specific row and value checked above before staging any delta.
                if !crate::persistence::claim_transaction_confirmation(
                    transaction,
                    &expected,
                    confirmed,
                    self.clock.now()?,
                )
                .await?
                {
                    return Ok(false);
                }
                let amount = expected.amount;
                let delta = if confirmed {
                    amount
                } else {
                    self.math.negative(amount.into())?
                };
                self.apply_delta(&selected, delta).await?;
                Ok(true)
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
            Err(error) if error.sql_commit_acknowledged() => Err(error),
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
