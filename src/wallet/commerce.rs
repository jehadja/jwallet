//! Prepare complete operations before applying their ledger and aggregate balance effects.
use super::WalletService;
use crate::{
    Error, NumberInput,
    models::{Transaction, TransactionType, Transfer, Wallet, WalletTarget},
    transfer::{TransferExtra, TransferOption, TransferStatus},
    transform::TransactionDto,
};
use indexmap::IndexMap;
use std::sync::Arc;

pub use crate::preparation::PreparedTransfer;
impl WalletService {
    pub(crate) async fn prepare_leg(
        &self,
        wallet: &Wallet,
        amount: String,
        kind: TransactionType,
        option: TransferOption,
    ) -> Result<TransactionDto, Error> {
        self.prepare_transaction(WalletTarget::Wallet(wallet), wallet, amount, kind, option)
            .await
    }
    pub(crate) async fn prepare_transaction(
        &self,
        actor: WalletTarget<'_>,
        wallet: &Wallet,
        amount: String,
        kind: TransactionType,
        option: TransferOption,
    ) -> Result<TransactionDto, Error> {
        self.check_minor_text(&amount)?;
        self.preparation
            .transaction(
                &self.preparation_context(),
                crate::preparation::TransactionRequest {
                    actor,
                    wallet,
                    amount,
                    kind,
                    option,
                },
            )
            .await
    }
    pub(crate) async fn prepare_transfer(
        &self,
        from: (WalletTarget<'_>, Arc<Wallet>),
        to: (WalletTarget<'_>, Arc<Wallet>),
        status: TransferStatus,
        amount: NumberInput,
        extra: Option<TransferExtra>,
    ) -> Result<PreparedTransfer, Error> {
        self.preparation
            .transfer(
                &self.preparation_context(),
                crate::preparation::TransferRequest {
                    from: from.0,
                    to: to.0,
                    wallets: Some((from.1, to.1)),
                    status,
                    amount,
                    extra,
                },
            )
            .await
    }
    pub(crate) async fn check_transfers(
        &self,
        transfers: &[PreparedTransfer],
    ) -> Result<(), Error> {
        self.consistency
            .check_transfers(&self.preparation_context(), transfers)
            .await
    }

    pub(crate) async fn prepare_leg_default(
        &self,
        request: crate::preparation::TransactionRequest<'_>,
    ) -> Result<TransactionDto, Error> {
        let crate::preparation::TransactionRequest {
            actor,
            wallet: _,
            amount,
            kind,
            option,
        } = request;
        self.check_positive(&amount)?;
        let cast = laravel::resolve::<dyn crate::cast::WalletCast>()
            .await
            .map_err(Error::from_framework_transport)?;
        let input = match actor {
            WalletTarget::Holder(owner) => crate::cast::ModelInput::holder(owner)?,
            WalletTarget::Wallet(wallet) => crate::cast::ModelInput::wallet(wallet),
        };
        let payable = cast.get_holder(input).await?;
        let wallet = cast.get_wallet(actor, true).await?;
        let wallet_id = crate::persistence::integer_key(wallet.key().as_ref())?;
        let amount = if kind == TransactionType::Withdraw {
            self.math.negative(amount.into())?
        } else {
            amount
        };
        let payable_id = payable.key()?.ok_or_else(|| {
            Error::from_parts(
                crate::ErrorKind::Type,
                "Payable model has no key",
                "0",
                crate::ErrorOrigin::External,
                None,
            )
        })?;
        let uuid = match option.uuid {
            Some(uuid) => uuid,
            None => self.identifier.generate()?,
        };
        let payable_type = payable.morph_kind()?;
        let created_at = self.clock.now()?;
        let updated_at = self.clock.now()?;
        Ok(TransactionDto {
            uuid,
            payable_type,
            payable_id,
            wallet_id,
            transaction_type: kind,
            amount: amount.into(),
            confirmed: option.confirmed,
            meta: option.meta,
            created_at,
            updated_at,
        })
    }
    pub(crate) async fn prepare_transfer_default(
        &self,
        from: (WalletTarget<'_>, Arc<Wallet>),
        to: (WalletTarget<'_>, Arc<Wallet>),
        status: TransferStatus,
        amount: NumberInput,
        extra: Option<TransferExtra>,
    ) -> Result<PreparedTransfer, Error> {
        let (from, sender) = from;
        let (to, receiver) = to;
        let (discount, fee, withdraw, deposit) = self
            .transfer_amounts(from, to, &sender, &receiver, amount)
            .await?;
        let (withdraw_option, deposit_option, uuid, extra) = self.transfer_options(extra)?;
        Ok(PreparedTransfer {
            withdraw: self
                .prepare_leg(
                    &sender,
                    withdraw,
                    TransactionType::Withdraw,
                    withdraw_option,
                )
                .await?,
            deposit: self
                .prepare_leg(&receiver, deposit, TransactionType::Deposit, deposit_option)
                .await?,
            from: sender,
            to: receiver,
            discount,
            fee,
            status,
            uuid,
            extra,
        })
    }
    pub(crate) async fn check_transfers_default(
        &self,
        transfers: &[PreparedTransfer],
    ) -> Result<(), Error> {
        let cast = laravel::resolve::<dyn crate::cast::WalletCast>()
            .await
            .map_err(Error::from_framework_transport)?;
        let mut wallets = Vec::with_capacity(transfers.len());
        let mut totals: IndexMap<String, String> = IndexMap::new();
        for transfer in transfers {
            let wallet = cast
                .get_wallet(WalletTarget::Wallet(&transfer.from), false)
                .await?;
            let total = totals.entry(wallet.uuid()).or_insert_with(|| "0".into());
            *total = self
                .math
                .sub(total.clone().into(), transfer.withdraw.amount.clone(), None)?;
            wallets.push(wallet);
        }
        for wallet in wallets {
            let amount = totals.get(&wallet.uuid()).map_or("-1", String::as_str);
            self.check_potential(&wallet, amount, false).await?;
        }
        Ok(())
    }
    pub(crate) async fn apply_leg(
        &self,
        actor: WalletTarget<'_>,
        leg: TransactionDto,
    ) -> Result<Arc<Transaction>, Error> {
        self.apply_transaction_objects(&[actor], &[&leg])
            .await?
            .into_iter()
            .next()
            .ok_or_else(|| Error::runtime("Transaction repository returned no single record"))
    }
    async fn apply_transaction_objects(
        &self,
        wallets: &[WalletTarget<'_>],
        objects: &[&dyn crate::transform::TransactionDtoContract],
    ) -> Result<Vec<Arc<Transaction>>, Error> {
        let assistant = laravel::resolve::<dyn crate::assistant::OperationAssistant>()
            .await
            .map_err(Error::from_framework_transport)?;
        let sums: IndexMap<_, _> = assistant.sums(objects)?.into_iter().collect();
        let transactions = self.make_transactions(objects).await?;
        let cast = laravel::resolve::<dyn crate::cast::WalletCast>()
            .await
            .map_err(Error::from_framework_transport)?;
        for wallet in wallets {
            let selected = cast.get_wallet(*wallet, true).await?;
            let key = crate::persistence::integer_key(selected.key().as_ref())?;
            let total = sums.get(&key).cloned().unwrap_or_else(|| "0".into());
            self.apply_delta(&selected, total).await?;
        }
        let dispatcher = laravel::resolve::<crate::events::DispatcherService>()
            .await
            .map_err(Error::from_framework_transport)?;
        for transaction in &transactions {
            dispatcher.transaction_created(transaction).await?;
        }
        Ok(transactions)
    }
    pub(crate) async fn apply_transfers(
        &self,
        transfers: Vec<PreparedTransfer>,
    ) -> Result<Vec<(String, Arc<Transfer>)>, Error> {
        // Source TransferService::apply owns a database boundary independently of
        // AtomicService, which may bypass its callback when a wallet is already locked.
        Box::pin(
            self.database
                .transaction(async || self.apply_transfers_inner(transfers).await),
        )
        .await
    }
    async fn apply_transfers_inner(
        &self,
        transfers: Vec<PreparedTransfer>,
    ) -> Result<Vec<(String, Arc<Transfer>)>, Error> {
        let cast = laravel::resolve::<dyn crate::cast::WalletCast>()
            .await
            .map_err(Error::from_framework_transport)?;
        let mut wallets = IndexMap::new();
        let mut links = Vec::with_capacity(transfers.len());
        for transfer in &transfers {
            for original in [&transfer.from, &transfer.to] {
                let selected = cast
                    .get_wallet(WalletTarget::Wallet(original), true)
                    .await?;
                wallets.insert(
                    crate::persistence::integer_key(selected.key().as_ref())?,
                    selected,
                );
            }
        }
        let objects: Vec<&dyn crate::transform::TransactionDtoContract> = transfers
            .iter()
            .flat_map(|transfer| {
                [
                    &transfer.withdraw as &dyn crate::transform::TransactionDtoContract,
                    &transfer.deposit as &dyn crate::transform::TransactionDtoContract,
                ]
            })
            .collect();
        let targets = wallets
            .values()
            .map(|wallet| WalletTarget::Wallet(wallet))
            .collect::<Vec<_>>();
        let transactions = self.apply_transaction_objects(&targets, &objects).await?;
        let by_uuid: std::collections::HashMap<_, _> = transactions
            .iter()
            .map(|row| (row.uuid(), row.clone()))
            .collect();
        for transfer in transfers {
            let withdrawal = by_uuid
                .get(&transfer.withdraw.uuid)
                .cloned()
                .ok_or_else(|| Error::runtime("Transaction repository omitted withdrawal UUID"))?;
            let deposit = by_uuid
                .get(&transfer.deposit.uuid)
                .cloned()
                .ok_or_else(|| Error::runtime("Transaction repository omitted deposit UUID"))?;
            let from = cast
                .get_wallet(WalletTarget::Wallet(&transfer.from), true)
                .await?;
            let to = cast
                .get_wallet(WalletTarget::Wallet(&transfer.to), true)
                .await?;
            links.push((
                from,
                to,
                withdrawal,
                deposit,
                transfer.discount,
                transfer.fee,
                transfer.status,
                transfer.uuid,
                transfer.extra,
            ));
        }
        let mut dtos = Vec::with_capacity(links.len());
        let mut relations = std::collections::HashMap::with_capacity(links.len());
        for (from, to, withdraw, deposit, discount, fee, status, uuid, extra) in links {
            let uuid = match uuid {
                Some(uuid) => uuid,
                None => self.identifier.generate()?,
            };
            dtos.push(crate::transform::TransferDto {
                uuid: uuid.clone(),
                deposit_id: crate::persistence::integer_key(deposit.key().as_ref())?,
                withdraw_id: crate::persistence::integer_key(withdraw.key().as_ref())?,
                status,
                from_id: crate::persistence::integer_key(from.key().as_ref())?,
                to_id: crate::persistence::integer_key(to.key().as_ref())?,
                discount,
                fee,
                extra,
                created_at: self.clock.now()?,
                updated_at: self.clock.now()?,
            });
            relations.insert(uuid, (from, to, withdraw, deposit));
        }
        let objects: Vec<&dyn crate::transform::TransferDtoContract> = dtos
            .iter()
            .map(|dto| dto as &dyn crate::transform::TransferDtoContract)
            .collect();
        let transfers = self.make_transfers(&objects).await?;
        let purchases: Vec<_> = transfers
            .iter()
            .filter(|transfer| {
                matches!(
                    transfer.status(),
                    TransferStatus::Paid | TransferStatus::Gift
                )
            })
            .cloned()
            .collect();
        if !purchases.is_empty() {
            laravel::resolve::<dyn crate::transfer::PurchaseRepository>()
                .await
                .map_err(Error::from_framework_transport)?
                .sync_by_transfers(&purchases)
                .await?;
        }
        let mut result = Vec::with_capacity(transfers.len());
        for transfer in transfers {
            let uuid = transfer.uuid();
            let (from, to, withdraw, deposit) = relations
                .remove(&uuid)
                .ok_or_else(|| Error::runtime("Transfer repository returned an unknown UUID"))?;
            transfer.set_relations(from, to, withdraw, deposit);
            result.push((uuid, transfer));
        }
        Ok(result)
    }
}

impl WalletService {
    pub(crate) async fn execute_gift(
        &self,
        payer: &dyn crate::product::Customer,
        recipient: WalletTarget<'_>,
        product: &dyn crate::product::Product,
        force: bool,
    ) -> Result<Arc<Transfer>, Error> {
        Box::pin(async {
            let atomic = laravel::resolve::<crate::atomic::AtomicService>()
                .await
                .map_err(Error::from_framework_transport)?;
            let cast = laravel::resolve::<dyn crate::cast::WalletCast>()
                .await
                .map_err(Error::from_framework_transport)?;
            atomic
                .block(payer.wallet_target(), async || {
                    let discount = laravel::resolve::<dyn crate::pricing::DiscountPolicy>()
                        .await
                        .map_err(Error::from_framework_transport)?
                        .get_discount(payer.wallet_target(), WalletTarget::Holder(product))
                        .await?;
                    let amount = self.math.sub(
                        product.amount_product(payer).await?.into(),
                        discount.into(),
                        None,
                    )?;
                    let fee = laravel::resolve::<dyn crate::pricing::TaxPolicy>()
                        .await
                        .map_err(Error::from_framework_transport)?
                        .get_fee(WalletTarget::Holder(product), amount.clone().into())
                        .await?;
                    let deductible = product.merchant_fee_deductible().is_some();
                    let withdraw = if deductible {
                        amount.clone()
                    } else {
                        self.math
                            .add(amount.clone().into(), fee.clone().into(), None)?
                    };
                    if !force {
                        self.check_potential_for(payer.wallet_target(), &withdraw, false)
                            .await?;
                    }
                    let deposit = if deductible {
                        let net = self.math.sub(amount.into(), fee.clone().into(), None)?;
                        if self.math.compare(net.clone().into(), 0.into())? < 0 {
                            "0".into()
                        } else {
                            net
                        }
                    } else {
                        amount
                    };
                    let sender = cast.get_wallet(payer.wallet_target(), true).await?;
                    let withdrawal = self
                        .apply_leg(
                            payer.wallet_target(),
                            self.prepare_transaction(
                                payer.wallet_target(),
                                &sender,
                                withdraw,
                                TransactionType::Withdraw,
                                TransferOption {
                                    meta: product.meta_product(),
                                    confirmed: true,
                                    uuid: None,
                                },
                            )
                            .await?,
                        )
                        .await?;
                    // The second metadata callback observes the completed withdrawal, as upstream.
                    let second_meta = product.meta_product();
                    let receiver = cast.get_wallet(WalletTarget::Holder(product), true).await?;
                    let deposited = self
                        .apply_leg(
                            WalletTarget::Holder(product),
                            self.prepare_transaction(
                                WalletTarget::Holder(product),
                                &receiver,
                                deposit,
                                TransactionType::Deposit,
                                TransferOption {
                                    meta: second_meta,
                                    confirmed: true,
                                    uuid: None,
                                },
                            )
                            .await?,
                        )
                        .await?;
                    let owner = cast.get_wallet(recipient, true).await?;
                    let receiver = cast.get_wallet(WalletTarget::Holder(product), true).await?;
                    let transfer = crate::persistence::create_transfer(
                        crate::persistence::TransferRecordInput {
                            from: &owner,
                            to: &receiver,
                            withdraw: &withdrawal,
                            deposit: &deposited,
                            status: TransferStatus::Gift,
                            discount,
                            fee: &fee,
                            extra: None,
                            uuid: self.identifier.generate()?,
                            created_at: self.clock.now()?,
                            updated_at: self.clock.now()?,
                        },
                    )
                    .await?;
                    if matches!(
                        transfer.status(),
                        TransferStatus::Paid | TransferStatus::Gift
                    ) {
                        laravel::resolve::<dyn crate::transfer::PurchaseRepository>()
                            .await
                            .map_err(Error::from_framework_transport)?
                            .sync_by_transfers(std::slice::from_ref(&transfer))
                            .await?;
                    }
                    Ok(crate::database::OrdinaryValue::new(transfer))
                })
                .await
                .map(crate::database::OrdinaryValue::into_inner)
        })
        .await
    }
}

impl WalletService {
    pub(crate) async fn make_transactions(
        &self,
        objects: &[&dyn crate::transform::TransactionDtoContract],
    ) -> Result<Vec<Arc<Transaction>>, Error> {
        if objects.is_empty() {
            return Ok(vec![]);
        }
        // Validate the final DTOs as well, including custom preparation policies.
        for object in objects {
            self.check_minor(object.amount())?;
        }
        let repository = laravel::resolve::<dyn crate::repository::TransactionRepository>()
            .await
            .map_err(Error::from_framework_transport)?;
        let rows = if let [object] = objects {
            vec![repository.insert_one(*object).await?]
        } else {
            repository.insert(objects).await?;
            let assistant = laravel::resolve::<dyn crate::assistant::OperationAssistant>()
                .await
                .map_err(Error::from_framework_transport)?;
            let inputs = objects
                .iter()
                .map(|object| crate::assistant::OperationDto::Transaction(*object))
                .collect::<Vec<_>>();
            let ids = assistant.uuids(&inputs)?;
            repository.find_by_uuids(&ids).await?
        };
        if rows.len() != objects.len()
            || rows
                .iter()
                .map(|row| row.uuid())
                .collect::<std::collections::HashSet<_>>()
                .len()
                != rows.len()
        {
            return Err(Error::runtime(
                "Transaction repository returned missing or duplicate records",
            ));
        }
        Ok(rows)
    }
    async fn make_transfers(
        &self,
        objects: &[&dyn crate::transform::TransferDtoContract],
    ) -> Result<Vec<Arc<Transfer>>, Error> {
        if objects.is_empty() {
            return Ok(vec![]);
        }
        let repository = laravel::resolve::<dyn crate::transfer::TransferRepository>()
            .await
            .map_err(Error::from_framework_transport)?;
        let rows = if let [object] = objects {
            vec![repository.insert_one(*object).await?]
        } else {
            repository.insert(objects).await?;
            let assistant = laravel::resolve::<dyn crate::assistant::OperationAssistant>()
                .await
                .map_err(Error::from_framework_transport)?;
            let inputs = objects
                .iter()
                .map(|object| crate::assistant::OperationDto::Transfer(*object))
                .collect::<Vec<_>>();
            let ids = assistant.uuids(&inputs)?;
            repository.find_by_uuids(&ids).await?
        };
        if rows.len() != objects.len()
            || rows
                .iter()
                .map(|row| row.uuid())
                .collect::<std::collections::HashSet<_>>()
                .len()
                != rows.len()
        {
            return Err(Error::runtime(
                "Transfer repository returned missing or duplicate records",
            ));
        }
        Ok(rows)
    }
}
