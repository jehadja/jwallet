//! Wallet materialization and monetary operations over configured SQL records.
use crate::{
    Error,
    models::Wallet,
    records::{AttributeValue as A, RecordSeed},
};
use std::sync::Arc;

pub struct WalletService {
    math: Arc<dyn crate::math::MathOperations>,
    identifier: Arc<dyn crate::identifier::IdentifierFactoryService>,
    clock: Arc<dyn crate::clock::ClockService>,
    database: Arc<crate::database::DatabaseService>,
    regulator: Arc<crate::regulator::RegulatorService>,
    defaults: crate::config::WalletDefaults,
    creating: Option<Arc<crate::config::WalletCreatingConfig>>,
    translator: Arc<dyn crate::translation::Translator>,
    models: Arc<dyn crate::repository::WalletModelRepository>,
    preparation: Arc<dyn crate::preparation::WalletPreparation>,
    consistency: Arc<dyn crate::preparation::ConsistencyPolicy>,
}
impl WalletService {
    pub async fn find_wallet(
        &self,
        key: Option<crate::state::WalletKey>,
    ) -> Result<Option<Arc<Wallet>>, Error> {
        match key {
            Some(key) => {
                self.models
                    .find_by_id(crate::persistence::integer_key(Some(&key))?)
                    .await
            }
            None => Ok(None),
        }
    }

    async fn cast_wallet_for_owner(
        &self,
        owner: &dyn crate::models::WalletOwner,
        save: bool,
    ) -> Result<Arc<Wallet>, Error> {
        laravel::resolve::<dyn crate::cast::WalletCast>()
            .await
            .map_err(Error::from_framework_transport)?
            .get_wallet(crate::models::WalletTarget::Holder(owner), save)
            .await
    }

    pub fn with_preparation(
        mut self,
        policy: Arc<dyn crate::preparation::WalletPreparation>,
    ) -> Self {
        self.preparation = policy;
        self
    }
    pub fn with_consistency(
        mut self,
        policy: Arc<dyn crate::preparation::ConsistencyPolicy>,
    ) -> Self {
        self.consistency = policy;
        self
    }
    pub(crate) fn preparation_context(&self) -> crate::preparation::PreparationContext<'_> {
        crate::preparation::PreparationContext::new(self, self.math.as_ref())
    }

    fn check_minor(&self, amount: &crate::NumberInput) -> Result<(), Error> {
        match amount {
            crate::NumberInput::Integer(_) => Ok(()),
            crate::NumberInput::Text(value) => self.check_minor_text(value),
            crate::NumberInput::LegacyFloat(value) => {
                self.check_minor_text(&crate::math::legacy_float_text(*value))
            }
        }
    }

    fn check_minor_text(&self, amount: &str) -> Result<(), Error> {
        if !self.consistency.allow_fractional_minor_units()
            && !crate::math::text_decimal::is_integral(amount)?
        {
            return Err(Error::from_parts(
                crate::ErrorKind::AmountInvalid,
                "The amount must be a whole number of minor units",
                "1",
                crate::ErrorOrigin::Package,
                None,
            ));
        }
        Ok(())
    }

    // Preserve the original preflight for lazy wallet creation. If preparation
    // increases the debit (e.g. a customer-paid fee), authorize the actual total.
    async fn check_prepared_debit(
        &self,
        prepared: &commerce::PreparedTransfer,
        requested: &str,
    ) -> Result<(), Error> {
        let debit = self.math.negative(prepared.withdraw.amount.clone())?;
        if self.math.compare(debit.clone().into(), requested.into())? > 0 {
            self.check_potential(&prepared.from, &debit, false).await?;
        }
        Ok(())
    }

    pub(crate) fn check_positive(&self, amount: &str) -> Result<(), Error> {
        self.consistency
            .check_positive(&self.preparation_context(), amount)
    }
    pub(crate) async fn check_potential(
        &self,
        wallet: &Wallet,
        amount: &str,
        allow_zero: bool,
    ) -> Result<(), Error> {
        self.consistency
            .check_potential(
                &self.preparation_context(),
                crate::preparation::PotentialRequest {
                    actor: crate::models::WalletTarget::Wallet(wallet),
                    amount,
                    allow_zero,
                },
            )
            .await
    }

    pub(crate) async fn check_potential_for(
        &self,
        actor: crate::models::WalletTarget<'_>,
        amount: &str,
        allow_zero: bool,
    ) -> Result<(), Error> {
        self.consistency
            .check_potential(
                &self.preparation_context(),
                crate::preparation::PotentialRequest {
                    actor,
                    amount,
                    allow_zero,
                },
            )
            .await
    }
    pub fn with_model_repository(
        mut self,
        repository: Arc<dyn crate::repository::WalletModelRepository>,
    ) -> Self {
        self.models = repository;
        self
    }
    pub fn with_translator(mut self, translator: Arc<dyn crate::translation::Translator>) -> Self {
        self.translator = translator;
        self
    }
    pub(crate) fn translate(&self, key: &str) -> Result<String, Error> {
        self.translator.get(key)
    }
    pub fn with_creating_configuration(
        mut self,
        configuration: Arc<crate::config::WalletCreatingConfig>,
    ) -> Self {
        self.creating = Some(configuration);
        self
    }
    fn creating_decimal_places(&self) -> i64 {
        self.creating
            .as_ref()
            .and_then(|configuration| configuration.decimal_places())
            .unwrap_or(self.defaults.decimal_places)
    }
    pub(crate) async fn wallet_balance(&self, wallet: &Wallet) -> Result<String, Error> {
        self.regulator.amount(wallet).await
    }
    pub(crate) async fn selected_model_wallet(
        &self,
        wallet: &Wallet,
        save: bool,
    ) -> Result<Arc<Wallet>, Error> {
        laravel::resolve::<dyn crate::cast::WalletCast>()
            .await
            .map_err(Error::from_framework_transport)?
            .get_wallet(crate::models::WalletTarget::Wallet(wallet), save)
            .await
    }
    pub(crate) async fn wallet_balance_int(&self, wallet: &Wallet) -> Result<i64, Error> {
        self.wallet_balance(wallet).await?.parse().map_err(|_| {
            Error::from_parts(
                crate::ErrorKind::IntegerOverflow,
                "Balance does not fit an i64",
                "0",
                crate::ErrorOrigin::External,
                None,
            )
        })
    }
    pub(crate) async fn wallet_balance_float(&self, wallet: &Wallet) -> Result<String, Error> {
        let decimal_places = wallet.decimal_places();
        let balance = wallet.balance().await?;
        laravel::resolve::<dyn crate::formatter::FormatterOperations>()
            .await
            .map_err(Error::from_framework_transport)?
            .float_value(balance.into(), decimal_places)
    }
    pub(crate) async fn wallet_balance_float_num(&self, wallet: &Wallet) -> Result<f64, Error> {
        self.wallet_balance_float(wallet)
            .await?
            .parse()
            .map_err(|_| Error::runtime("Invalid floating balance"))
    }
    pub(crate) async fn wallet_save(&self, wallet: &Wallet, _quiet: bool) -> Result<bool, Error> {
        crate::persistence::save_wallet(wallet).await
    }
    async fn deposit_for(
        &self,
        actor: crate::models::WalletTarget<'_>,
        amount: crate::MinorAmount,
        meta: Option<crate::Metadata>,
        confirmed: bool,
    ) -> Result<Arc<crate::models::Transaction>, Error> {
        let atomic = laravel::resolve::<crate::atomic::AtomicService>()
            .await
            .map_err(Error::from_framework_transport)?;
        atomic
            .block_with_wallet(actor, async |wallet| {
                self.change(
                    actor,
                    &wallet,
                    amount,
                    meta,
                    confirmed,
                    crate::models::TransactionType::Deposit,
                )
                .await
                .map(crate::database::OrdinaryValue::new)
            })
            .await
            .map(crate::database::OrdinaryValue::into_inner)
    }
    pub(crate) async fn wallet_deposit(
        &self,
        wallet: &Wallet,
        amount: crate::MinorAmount,
        meta: Option<crate::Metadata>,
        confirmed: bool,
    ) -> Result<Arc<crate::models::Transaction>, Error> {
        self.deposit_for(
            crate::models::WalletTarget::Wallet(wallet),
            amount,
            meta,
            confirmed,
        )
        .await
    }
    pub(crate) async fn wallet_withdraw(
        &self,
        wallet: &Wallet,
        amount: crate::MinorAmount,
        meta: Option<crate::Metadata>,
        confirmed: bool,
        force: bool,
    ) -> Result<Arc<crate::models::Transaction>, Error> {
        self.withdraw_from(
            crate::models::WalletTarget::Wallet(wallet),
            amount,
            meta,
            confirmed,
            force,
        )
        .await
    }
    async fn withdraw_from(
        &self,
        actor: crate::models::WalletTarget<'_>,
        amount: crate::MinorAmount,
        meta: Option<crate::Metadata>,
        confirmed: bool,
        force: bool,
    ) -> Result<Arc<crate::models::Transaction>, Error> {
        let atomic = laravel::resolve::<crate::atomic::AtomicService>()
            .await
            .map_err(Error::from_framework_transport)?;
        atomic
            .block_with_wallet(actor, async |wallet| {
                if !force {
                    let input = match &amount {
                        crate::MinorAmount::Integer(value) => value.to_string(),
                        crate::MinorAmount::Text(value) => value.clone(),
                    };
                    self.check_minor_text(&input)?;
                    self.check_potential_for(actor, &input, false).await?;
                    let transaction =
                        Box::pin(self.withdraw_from(actor, amount, meta, confirmed, true)).await?;
                    return Ok(crate::database::OrdinaryValue::new(transaction));
                }
                let transaction = self
                    .change(
                        actor,
                        &wallet,
                        amount,
                        meta,
                        confirmed,
                        crate::models::TransactionType::Withdraw,
                    )
                    .await?;
                Ok(crate::database::OrdinaryValue::new(transaction))
            })
            .await
            .map(crate::database::OrdinaryValue::into_inner)
    }
    async fn change(
        &self,
        actor: crate::models::WalletTarget<'_>,
        wallet: &Wallet,
        amount: crate::MinorAmount,
        meta: Option<crate::Metadata>,
        confirmed: bool,
        kind: crate::models::TransactionType,
    ) -> Result<Arc<crate::models::Transaction>, Error> {
        // One allocation bounds the size of futures composed inside nested database scopes.
        Box::pin(self.change_inner(actor, wallet, amount, meta, confirmed, kind)).await
    }
    async fn change_inner(
        &self,
        actor: crate::models::WalletTarget<'_>,
        wallet: &Wallet,
        amount: crate::MinorAmount,
        meta: Option<crate::Metadata>,
        confirmed: bool,
        kind: crate::models::TransactionType,
    ) -> Result<Arc<crate::models::Transaction>, Error> {
        let amount = match amount {
            crate::MinorAmount::Integer(n) => n.to_string(),
            crate::MinorAmount::Text(s) => s,
        };
        let transaction = self
            .database
            .transaction(async || {
                let transaction_dto = self
                    .prepare_transaction(
                        actor,
                        wallet,
                        amount,
                        kind,
                        crate::transfer::TransferOption {
                            meta,
                            confirmed,
                            uuid: None,
                        },
                    )
                    .await?;
                let assistant = laravel::resolve::<dyn crate::assistant::OperationAssistant>()
                    .await
                    .map_err(Error::from_framework_transport)?;
                let totals = assistant
                    .sums(&[&transaction_dto])?
                    .into_iter()
                    .collect::<indexmap::IndexMap<_, _>>();
                let transaction = self
                    .make_transactions(&[&transaction_dto])
                    .await?
                    .into_iter()
                    .next()
                    .ok_or_else(|| {
                        Error::runtime("Transaction repository returned no single record")
                    })?;
                let selected = laravel::resolve::<dyn crate::cast::WalletCast>()
                    .await
                    .map_err(Error::from_framework_transport)?
                    .get_wallet(actor, true)
                    .await?;
                let selected_key = crate::persistence::integer_key(selected.key().as_ref())?;
                let delta = totals
                    .get(&selected_key)
                    .cloned()
                    .unwrap_or_else(|| "0".into());
                self.apply_delta(&selected, delta).await?;
                laravel::resolve::<crate::events::DispatcherService>()
                    .await
                    .map_err(Error::from_framework_transport)?
                    .transaction_created(&transaction)
                    .await?;
                Ok(crate::database::OrdinaryValue::new(transaction))
            })
            .await
            .map(crate::database::OrdinaryValue::into_inner)?;
        Ok(transaction)
    }
    /// Query the holder's actual configured wallet transactions.
    pub async fn wallet_transactions(
        &self,
        holder: &dyn crate::models::WalletOwner,
    ) -> Result<crate::models::TransactionQuery, Error> {
        let wallet = self.cast_wallet_for_owner(holder, false).await?;
        let mut query = crate::models::TransactionQuery::for_wallet(wallet.key());
        query.parent_connection = wallet
            .record_state()
            .expect("wallet state")
            .configured_connection();
        Ok(query)
    }
    pub(crate) async fn transfer_query_for(
        &self,
        actor: crate::models::WalletTarget<'_>,
        received: bool,
    ) -> Result<crate::models::TransferQuery, Error> {
        let cast = laravel::resolve::<dyn crate::cast::WalletCast>()
            .await
            .map_err(Error::from_framework_transport)?;
        let wallet = cast.get_wallet(actor, false).await?;
        let query = crate::models::TransferQuery::default();
        let query = if received {
            query.where_to_id(wallet.key())
        } else {
            query.where_in_from_ids(&[wallet.key()])
        };
        Ok(query.with_parent_connection(
            wallet
                .record_state()
                .expect("wallet state")
                .configured_connection(),
        ))
    }
    pub async fn transfers(
        &self,
        holder: &dyn crate::models::WalletOwner,
    ) -> Result<crate::models::TransferQuery, Error> {
        self.transfer_query_for(crate::models::WalletTarget::Holder(holder), false)
            .await
    }
    pub async fn received_transfers(
        &self,
        holder: &dyn crate::models::WalletOwner,
    ) -> Result<crate::models::TransferQuery, Error> {
        self.transfer_query_for(crate::models::WalletTarget::Holder(holder), true)
            .await
    }
    pub async fn transfer(
        &self,
        from: crate::models::WalletTarget<'_>,
        to: crate::models::WalletTarget<'_>,
        amount: impl Into<crate::MinorAmount>,
        extra: Option<crate::transfer::TransferExtra>,
    ) -> Result<Arc<crate::models::Transfer>, Error> {
        self.transfer_inner(from, to, amount.into(), extra, false)
            .await
    }
    pub async fn force_transfer(
        &self,
        from: crate::models::WalletTarget<'_>,
        to: crate::models::WalletTarget<'_>,
        amount: impl Into<crate::MinorAmount>,
        extra: Option<crate::transfer::TransferExtra>,
    ) -> Result<Arc<crate::models::Transfer>, Error> {
        self.transfer_inner(from, to, amount.into(), extra, true)
            .await
    }
    pub async fn safe_transfer(
        &self,
        from: crate::models::WalletTarget<'_>,
        to: crate::models::WalletTarget<'_>,
        amount: impl Into<crate::MinorAmount>,
        extra: Option<crate::transfer::TransferExtra>,
    ) -> Result<Option<Arc<crate::models::Transfer>>, Error> {
        match self.transfer(from, to, amount, extra).await {
            Ok(transfer) => Ok(Some(transfer)),
            Err(error) if error.can_suppress() => Ok(None),
            Err(error) => Err(error),
        }
    }
    async fn transfer_inner(
        &self,
        from: crate::models::WalletTarget<'_>,
        to: crate::models::WalletTarget<'_>,
        amount: crate::MinorAmount,
        extra: Option<crate::transfer::TransferExtra>,
        force: bool,
    ) -> Result<Arc<crate::models::Transfer>, Error> {
        Box::pin(self.transfer_impl(from, to, amount, extra, force)).await
    }
    async fn transfer_impl(
        &self,
        from: crate::models::WalletTarget<'_>,
        to: crate::models::WalletTarget<'_>,
        amount: crate::MinorAmount,
        extra: Option<crate::transfer::TransferExtra>,
        force: bool,
    ) -> Result<Arc<crate::models::Transfer>, Error> {
        let atomic = laravel::resolve::<crate::atomic::AtomicService>()
            .await
            .map_err(Error::from_framework_transport)?;
        atomic
            .block_transfer(from, to, async || {
                let amount = match amount {
                    crate::MinorAmount::Integer(value) => value.to_string(),
                    crate::MinorAmount::Text(value) => value,
                };
                self.check_minor_text(&amount)?;
                if !force {
                    self.check_potential_for(from, &amount, false).await?;
                }
                let prepared = self
                    .preparation
                    .transfer(
                        &self.preparation_context(),
                        crate::preparation::TransferRequest {
                            from,
                            to,
                            wallets: None,
                            status: crate::transfer::TransferStatus::Transfer,
                            amount: amount.clone().into(),
                            extra,
                        },
                    )
                    .await?;
                if !force {
                    self.check_prepared_debit(&prepared, &amount).await?;
                }
                let transfer = self
                    .apply_transfers(vec![prepared])
                    .await?
                    .into_iter()
                    .next()
                    .map(|(_, transfer)| transfer)
                    .ok_or_else(|| {
                        Error::runtime("Transfer repository returned no single record")
                    })?;
                Ok(crate::database::OrdinaryValue::new(transfer))
            })
            .await
            .map(crate::database::OrdinaryValue::into_inner)
    }
    pub(crate) async fn transfer_amounts(
        &self,
        from: crate::models::WalletTarget<'_>,
        to: crate::models::WalletTarget<'_>,
        sender: &Wallet,
        receiver: &Wallet,
        amount: crate::NumberInput,
    ) -> Result<(i64, String, String, String), Error> {
        self.check_minor(&amount)?;
        let discount = laravel::resolve::<dyn crate::pricing::DiscountPolicy>()
            .await
            .map_err(Error::from_framework_transport)?
            .get_discount(from, to)
            .await?;
        let fee = laravel::resolve::<dyn crate::pricing::TaxPolicy>()
            .await
            .map_err(Error::from_framework_transport)?
            .get_fee(to, amount.clone())
            .await?;
        self.check_minor_text(&fee)?;
        let net = self
            .math
            .sub(amount, discount.into(), Some(receiver.decimal_places()))?;
        let net = if self.math.compare(net.clone().into(), 0.into())? < 0 {
            "0".into()
        } else {
            net
        };
        let deductible = match to {
            crate::models::WalletTarget::Holder(owner) => owner.merchant_fee_deductible().is_some(),
            crate::models::WalletTarget::Wallet(wallet) => {
                wallet.merchant_fee_deductible_capability().is_some()
            }
        };
        let (withdraw, deposit) = if deductible {
            let deposit = self.math.sub(
                net.clone().into(),
                fee.clone().into(),
                Some(receiver.decimal_places()),
            )?;
            (
                net,
                if self.math.compare(deposit.clone().into(), 0.into())? < 0 {
                    "0".into()
                } else {
                    deposit
                },
            )
        } else {
            (
                self.math.add(
                    net.clone().into(),
                    fee.clone().into(),
                    Some(sender.decimal_places()),
                )?,
                net,
            )
        };
        Ok((discount, fee, withdraw, deposit))
    }
    async fn apply_delta(&self, wallet: &Wallet, delta: String) -> Result<(), Error> {
        self.regulator.stage(wallet, delta).await.map(drop)
    }
    pub(crate) fn check_positive_default(&self, amount: &str) -> Result<(), Error> {
        if self.math.compare(amount.into(), 0.into())? < 0 {
            return Err(Error::from_parts(
                crate::ErrorKind::AmountInvalid,
                self.translate("wallet::errors.price_positive")?,
                "1",
                crate::ErrorOrigin::Package,
                None,
            ));
        }
        Ok(())
    }
    pub(crate) async fn check_potential_default(
        &self,
        wallet: &Wallet,
        amount: &str,
        allow_zero: bool,
    ) -> Result<(), Error> {
        self.check_potential_for_default(
            crate::models::WalletTarget::Wallet(wallet),
            amount,
            allow_zero,
        )
        .await
    }
    pub(crate) async fn check_potential_for_default(
        &self,
        actor: crate::models::WalletTarget<'_>,
        amount: &str,
        allow_zero: bool,
    ) -> Result<(), Error> {
        let selected = laravel::resolve::<dyn crate::cast::WalletCast>()
            .await
            .map_err(Error::from_framework_transport)?
            .get_wallet(actor, false)
            .await?;
        let available = self.math.add(
            selected.balance().await?.into(),
            selected.credit().into(),
            None,
        )?;
        let zero = self.math.compare(amount.into(), 0.into())?;
        if zero != 0 && self.math.compare(available.clone().into(), 0.into())? == 0 {
            return Err(Error::from_parts(
                crate::ErrorKind::BalanceIsEmpty,
                self.translate("wallet::errors.wallet_empty")?,
                "2",
                crate::ErrorOrigin::Package,
                None,
            ));
        }
        if !self.consistency.can_withdraw(
            &self.preparation_context(),
            available.into(),
            amount.into(),
            allow_zero,
        )? {
            return Err(Error::from_parts(
                crate::ErrorKind::InsufficientFunds,
                self.translate("wallet::errors.insufficient_funds")?,
                "16",
                crate::ErrorOrigin::Package,
                None,
            ));
        }
        Ok(())
    }
    fn transfer_options(
        &self,
        extra: Option<crate::transfer::TransferExtra>,
    ) -> Result<
        (
            crate::transfer::TransferOption,
            crate::transfer::TransferOption,
            Option<String>,
            Option<crate::Metadata>,
        ),
        Error,
    > {
        use crate::transfer::{TransferExtra, TransferLegInput, TransferOption};
        let option = |input: Option<TransferLegInput>| match input {
            Some(TransferLegInput::Option(v)) => v,
            Some(TransferLegInput::Metadata(meta)) => TransferOption {
                meta: Some(meta),
                confirmed: true,
                uuid: None,
            },
            None => TransferOption {
                meta: None,
                confirmed: true,
                uuid: None,
            },
        };
        match extra {
            Some(TransferExtra::Options(extra)) => Ok((
                option(extra.withdraw),
                option(extra.deposit),
                extra.uuid,
                extra.extra,
            )),
            Some(TransferExtra::Metadata(meta)) => Ok((
                option(Some(TransferLegInput::Metadata(meta.clone()))),
                option(Some(TransferLegInput::Metadata(meta))),
                None,
                None,
            )),
            None => Ok((option(None), option(None), None, None)),
        }
    }
    pub async fn wallet_for_owner(
        &self,
        owner: &(impl crate::models::ModelOwner + ?Sized),
    ) -> Result<Arc<Wallet>, Error> {
        self.wallet_for(owner).await
    }
    pub async fn transactions(
        &self,
        holder: &dyn crate::models::WalletOwner,
    ) -> Result<crate::models::TransactionQuery, Error> {
        let cast = laravel::resolve::<dyn crate::cast::WalletCast>()
            .await
            .map_err(Error::from_framework_transport)?;
        let model = cast
            .get_holder(crate::cast::ModelInput::holder(holder)?)
            .await?;
        let mut query =
            crate::models::TransactionQuery::for_payable(model.morph_kind()?, model.key()?);
        if let Ok(metadata) = model.default_wallet_metadata() {
            query.parent_connection = metadata.model_connection()?;
        }
        Ok(query)
    }
    pub fn relation_loaded(
        &self,
        holder: &(impl crate::models::ModelOwner + ?Sized),
        relation: &str,
    ) -> Result<bool, Error> {
        Ok(holder.holder_ref().wallet_relation_loaded(relation))
    }
    pub async fn balance(&self, holder: &dyn crate::models::WalletOwner) -> Result<String, Error> {
        self.wallet_balance(self.cast_wallet_for_owner(holder, false).await?.as_ref())
            .await
    }
    pub async fn balance_int(&self, holder: &dyn crate::models::WalletOwner) -> Result<i64, Error> {
        self.wallet_balance_int(self.cast_wallet_for_owner(holder, false).await?.as_ref())
            .await
    }
    pub async fn balance_float(
        &self,
        holder: &dyn crate::models::WalletOwner,
    ) -> Result<String, Error> {
        self.wallet_balance_float(self.cast_wallet_for_owner(holder, false).await?.as_ref())
            .await
    }
    pub async fn balance_float_num(
        &self,
        holder: &dyn crate::models::WalletOwner,
    ) -> Result<f64, Error> {
        self.wallet_balance_float_num(self.cast_wallet_for_owner(holder, false).await?.as_ref())
            .await
    }
    pub async fn force_withdraw(
        &self,
        holder: &dyn crate::models::WalletOwner,
        amount: impl Into<crate::MinorAmount>,
        meta: Option<crate::Metadata>,
        confirmed: bool,
    ) -> Result<Arc<crate::models::Transaction>, Error> {
        self.withdraw_from(
            crate::models::WalletTarget::Holder(holder),
            amount.into(),
            meta,
            confirmed,
            true,
        )
        .await
    }
    pub(crate) async fn wallet_can_withdraw(
        &self,
        wallet: &Wallet,
        amount: crate::MinorAmount,
        allow_zero: bool,
    ) -> Result<bool, Error> {
        let selected = self.selected_model_wallet(wallet, true).await?;
        let balance = self.math.add(
            wallet.balance().await?.into(),
            selected.credit().into(),
            None,
        )?;
        self.consistency.can_withdraw(
            &self.preparation_context(),
            balance.into(),
            amount.into(),
            allow_zero,
        )
    }
    pub async fn can_withdraw(
        &self,
        holder: &dyn crate::models::WalletOwner,
        amount: impl Into<crate::MinorAmount>,
        allow_zero: bool,
    ) -> Result<bool, Error> {
        let wallet = self.cast_wallet_for_owner(holder, true).await?;
        let amount: crate::NumberInput = amount.into().into();
        let balance = self.math.add(
            self.balance(holder).await?.into(),
            wallet.credit().into(),
            None,
        )?;
        self.consistency.can_withdraw(
            &self.preparation_context(),
            balance.into(),
            amount,
            allow_zero,
        )
    }
    pub fn new(
        math: Arc<dyn crate::math::MathOperations>,
        identifier: Arc<dyn crate::identifier::IdentifierFactoryService>,
        clock: Arc<dyn crate::clock::ClockService>,
        database: Arc<crate::database::DatabaseService>,
        regulator: Arc<crate::regulator::RegulatorService>,
        defaults: crate::config::WalletDefaults,
    ) -> Self {
        Self {
            math,
            identifier,
            clock,
            database,
            regulator,
            defaults,
            creating: None,
            translator: Arc::new(crate::translation::CatalogTranslator::default()),
            models: Arc::new(crate::repository::WalletRepository),
            preparation: Arc::new(crate::preparation::DefaultPreparation),
            consistency: Arc::new(crate::preparation::DefaultConsistency),
        }
    }
    async fn attach_default_holder(
        &self,
        holder: &(impl crate::models::ModelOwner + ?Sized),
        wallet: &Wallet,
    ) -> Result<(), Error> {
        if !wallet.relation_loaded("holder") {
            let cast = laravel::resolve::<dyn crate::cast::WalletCast>()
                .await
                .map_err(Error::from_framework_transport)?;
            let model = cast
                .get_holder(crate::cast::ModelInput::model(holder)?)
                .await?;
            if let Some(snapshot) = model
                .default_wallet_metadata()?
                .retain_without_relations()?
            {
                wallet.set_holder(snapshot);
            }
        }
        Ok(())
    }
    pub async fn wallet_for(
        &self,
        holder: &(impl crate::models::ModelOwner + ?Sized),
    ) -> Result<Arc<Wallet>, Error> {
        match holder.holder_ref().wallet_relation_state() {
            crate::models::CachedWallet::Null => {
                return Err(Error::from_parts(
                    crate::ErrorKind::Type,
                    "Loaded wallet relation is null",
                    "0",
                    crate::ErrorOrigin::External,
                    None,
                ));
            }
            crate::models::CachedWallet::Loaded(wallet) => {
                self.attach_default_holder(holder, &wallet).await?;
                return Ok(wallet);
            }
            crate::models::CachedWallet::Unloaded => {}
        }
        let cast = laravel::resolve::<dyn crate::cast::WalletCast>()
            .await
            .map_err(Error::from_framework_transport)?;
        let parent = cast
            .get_holder(crate::cast::ModelInput::model(holder)?)
            .await?;
        let metadata = parent.default_wallet_metadata()?;
        let key = metadata.relation_key()?;
        let kind = metadata.relation_morph()?;
        let connection = metadata.model_connection()?;
        let found = if key.is_some() {
            crate::persistence::find_wallet_on(
                &kind,
                key.as_ref(),
                &self.defaults.slug,
                true,
                connection.as_deref(),
            )
            .await?
        } else {
            None
        };
        let candidate = match found {
            Some(wallet) => wallet,
            None => {
                let model = cast.get_model(crate::cast::ModelInput::from_view(parent))?;
                let metadata = model.default_wallet_metadata()?;
                let slug = metadata
                    .dynamic_default_slug()?
                    .unwrap_or_else(|| self.defaults.slug.clone());
                let mut attributes: indexmap::IndexMap<String, A> = indexmap::IndexMap::from([
                    ("holder_type".into(), A::Text(kind)),
                    (
                        "holder_id".into(),
                        key.as_ref()
                            .map(crate::persistence::key_value)
                            .unwrap_or(A::Null),
                    ),
                    ("uuid".into(), A::Text(self.identifier.generate()?)),
                    (
                        "decimal_places".into(),
                        A::Integer(self.defaults.decimal_places),
                    ),
                ]);
                if let Some(creating) = &self.creating {
                    attributes.extend(creating.attributes());
                }
                attributes.extend([
                    ("name".into(), A::Text(self.defaults.name.clone())),
                    ("slug".into(), A::Text(slug)),
                    ("meta".into(), A::Json(self.defaults.meta.clone())),
                    ("balance".into(), A::Integer(0)),
                ]);
                let wallet = crate::persistence::wallet_from_seed(RecordSeed {
                    connection,
                    table: Some(crate::persistence::wallet_table()),
                    attributes: attributes.into_iter().collect(),
                    ..RecordSeed::empty()
                })
                .await?;
                if metadata.model_exists()?
                    && let Some(snapshot) = metadata.retain_without_relations()?
                {
                    wallet.set_holder(snapshot);
                }
                wallet
            }
        };
        // The relation is loaded before the public accessor attaches its holder.
        let wallet = holder.holder_ref().cache_wallet_if_absent(candidate);
        self.attach_default_holder(holder, &wallet).await?;
        Ok(wallet)
    }
    pub async fn deposit(
        &self,
        holder: &dyn crate::models::WalletOwner,
        amount: impl Into<crate::MinorAmount>,
        meta: Option<crate::Metadata>,
        confirmed: bool,
    ) -> Result<Arc<crate::models::Transaction>, Error> {
        self.deposit_for(
            crate::models::WalletTarget::Holder(holder),
            amount.into(),
            meta,
            confirmed,
        )
        .await
    }
    pub async fn withdraw(
        &self,
        holder: &dyn crate::models::WalletOwner,
        amount: impl Into<crate::MinorAmount>,
        meta: Option<crate::Metadata>,
        confirmed: bool,
    ) -> Result<Arc<crate::models::Transaction>, Error> {
        self.withdraw_from(
            crate::models::WalletTarget::Holder(holder),
            amount.into(),
            meta,
            confirmed,
            false,
        )
        .await
    }
}

mod named;

pub mod creation;

mod confirmation;

mod fractional;

pub(crate) mod commerce;

mod batch;

mod exchange;

mod replay;
