use super::*;
impl WalletService {
    async fn fractional_minor(
        &self,
        wallet: &Wallet,
        amount: crate::NumberInput,
    ) -> Result<String, Error> {
        let decimal_places = wallet.decimal_places();
        let factor = self.math.pow_ten(decimal_places.into())?;
        self.math.round(
            self.math
                .mul(amount, factor.into(), Some(decimal_places))?
                .into(),
            0,
        )
    }
    pub async fn deposit_float(
        &self,
        holder: &dyn crate::models::WalletOwner,
        amount: impl Into<crate::NumberInput>,
        meta: Option<crate::Metadata>,
        confirmed: bool,
    ) -> Result<Arc<crate::models::Transaction>, Error> {
        let wallet = self.cast_wallet_for_owner(holder, true).await?;
        let amount = self.fractional_minor(&wallet, amount.into()).await?;
        self.deposit(holder, amount, meta, confirmed).await
    }
    pub(crate) async fn wallet_deposit_float(
        &self,
        wallet: &Wallet,
        amount: crate::NumberInput,
        meta: Option<crate::Metadata>,
        confirmed: bool,
    ) -> Result<Arc<crate::models::Transaction>, Error> {
        let selected = laravel::resolve::<dyn crate::cast::WalletCast>()
            .await
            .map_err(Error::from_framework_transport)?
            .get_wallet(crate::models::WalletTarget::Wallet(wallet), true)
            .await?;
        let amount = self.fractional_minor(&selected, amount).await?;
        self.wallet_deposit(wallet, amount.into(), meta, confirmed)
            .await
    }
    pub async fn withdraw_float(
        &self,
        holder: &dyn crate::models::WalletOwner,
        amount: impl Into<crate::NumberInput>,
        meta: Option<crate::Metadata>,
        confirmed: bool,
    ) -> Result<Arc<crate::models::Transaction>, Error> {
        let wallet = self.cast_wallet_for_owner(holder, true).await?;
        let amount = self.fractional_minor(&wallet, amount.into()).await?;
        self.withdraw(holder, amount, meta, confirmed).await
    }
    pub(crate) async fn wallet_withdraw_float(
        &self,
        wallet: &Wallet,
        amount: crate::NumberInput,
        meta: Option<crate::Metadata>,
        confirmed: bool,
    ) -> Result<Arc<crate::models::Transaction>, Error> {
        let selected = laravel::resolve::<dyn crate::cast::WalletCast>()
            .await
            .map_err(Error::from_framework_transport)?
            .get_wallet(crate::models::WalletTarget::Wallet(wallet), true)
            .await?;
        let amount = self.fractional_minor(&selected, amount).await?;
        self.wallet_withdraw(wallet, amount.into(), meta, confirmed, false)
            .await
    }
    pub async fn force_withdraw_float(
        &self,
        holder: &dyn crate::models::WalletOwner,
        amount: impl Into<crate::NumberInput>,
        meta: Option<crate::Metadata>,
        confirmed: bool,
    ) -> Result<Arc<crate::models::Transaction>, Error> {
        let wallet = self.cast_wallet_for_owner(holder, true).await?;
        let amount = self.fractional_minor(&wallet, amount.into()).await?;
        self.force_withdraw(holder, amount, meta, confirmed).await
    }
    pub(crate) async fn wallet_force_withdraw_float(
        &self,
        wallet: &Wallet,
        amount: crate::NumberInput,
        meta: Option<crate::Metadata>,
        confirmed: bool,
    ) -> Result<Arc<crate::models::Transaction>, Error> {
        let selected = laravel::resolve::<dyn crate::cast::WalletCast>()
            .await
            .map_err(Error::from_framework_transport)?
            .get_wallet(crate::models::WalletTarget::Wallet(wallet), true)
            .await?;
        let amount = self.fractional_minor(&selected, amount).await?;
        self.wallet_withdraw(wallet, amount.into(), meta, confirmed, true)
            .await
    }
    pub(crate) async fn wallet_can_withdraw_float(
        &self,
        wallet: &Wallet,
        amount: crate::NumberInput,
    ) -> Result<bool, Error> {
        let selected = self.selected_model_wallet(wallet, true).await?;
        let amount = self.fractional_minor(&selected, amount).await?;
        self.wallet_can_withdraw(wallet, amount.into(), false).await
    }
    pub async fn can_withdraw_float(
        &self,
        holder: &dyn crate::models::WalletOwner,
        amount: impl Into<crate::NumberInput>,
    ) -> Result<bool, Error> {
        let wallet = self.cast_wallet_for_owner(holder, true).await?;
        let amount = self.fractional_minor(&wallet, amount.into()).await?;
        self.can_withdraw(holder, amount, false).await
    }
    pub async fn transfer_float(
        &self,
        from: crate::models::WalletTarget<'_>,
        to: crate::models::WalletTarget<'_>,
        amount: impl Into<crate::NumberInput>,
        extra: Option<crate::transfer::TransferExtra>,
    ) -> Result<Arc<crate::models::Transfer>, Error> {
        let cast = laravel::resolve::<dyn crate::cast::WalletCast>()
            .await
            .map_err(Error::from_framework_transport)?;
        let wallet = cast.get_wallet(from, true).await?;
        let amount = self.fractional_minor(&wallet, amount.into()).await?;
        self.transfer(from, to, amount, extra).await
    }
    pub async fn safe_transfer_float(
        &self,
        from: crate::models::WalletTarget<'_>,
        to: crate::models::WalletTarget<'_>,
        amount: impl Into<crate::NumberInput>,
        extra: Option<crate::transfer::TransferExtra>,
    ) -> Result<Option<Arc<crate::models::Transfer>>, Error> {
        let cast = laravel::resolve::<dyn crate::cast::WalletCast>()
            .await
            .map_err(Error::from_framework_transport)?;
        let wallet = cast.get_wallet(from, true).await?;
        let amount = self.fractional_minor(&wallet, amount.into()).await?;
        self.safe_transfer(from, to, amount, extra).await
    }
    pub async fn force_transfer_float(
        &self,
        from: crate::models::WalletTarget<'_>,
        to: crate::models::WalletTarget<'_>,
        amount: impl Into<crate::NumberInput>,
        extra: Option<crate::transfer::TransferExtra>,
    ) -> Result<Arc<crate::models::Transfer>, Error> {
        let cast = laravel::resolve::<dyn crate::cast::WalletCast>()
            .await
            .map_err(Error::from_framework_transport)?;
        let wallet = cast.get_wallet(from, true).await?;
        let amount = self.fractional_minor(&wallet, amount.into()).await?;
        self.force_transfer(from, to, amount, extra).await
    }
}
