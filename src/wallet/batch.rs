//! Native batch commands prepare outside the atomic write boundary, then apply as one unit.
use super::WalletService;
use crate::{
    Error, NumberInput,
    api::{AmountUnit, TransactionCommand, TransferCommand},
    models::{Transaction, Wallet, WalletTarget},
    transfer::{TransferOption, TransferStatus},
    transform::TransactionDto,
};
use indexmap::IndexMap;
use std::sync::Arc;
fn amount_text(amount: NumberInput) -> String {
    match amount {
        NumberInput::Integer(value) => value.to_string(),
        NumberInput::Text(value) => value,
        NumberInput::LegacyFloat(value) => crate::math::legacy_float_text(value),
    }
}
impl WalletService {
    pub(crate) async fn transaction_commands(
        &self,
        queries: Vec<TransactionCommand<'_>>,
        checked: bool,
    ) -> Result<Vec<(String, Arc<Transaction>)>, Error> {
        Box::pin(async {
            let cast = laravel::resolve::<dyn crate::cast::WalletCast>()
                .await
                .map_err(Error::from_framework_transport)?;
            let atomic = laravel::resolve::<crate::atomic::AtomicService>()
                .await
                .map_err(Error::from_framework_transport)?;
            let assistant = laravel::resolve::<dyn crate::assistant::OperationAssistant>()
                .await
                .map_err(Error::from_framework_transport)?;
            let inputs = queries.iter().map(|query| query.target).collect::<Vec<_>>();
            let selection = assistant.wallets(&inputs).await?;
            selection.require_inputs(inputs.len())?;
            let wallets: IndexMap<_, _> = selection.wallets.into_iter().collect();
            let preparation_wallets = selection.per_input;
            let mut prepared = Vec::with_capacity(queries.len());
            for (query, initial_wallet) in queries.into_iter().zip(preparation_wallets) {
                let wallet = if query.unit == AmountUnit::Fractional {
                    cast.get_wallet(query.target, true).await?
                } else {
                    initial_wallet
                };
                let amount = if query.unit == AmountUnit::Fractional {
                    laravel::resolve::<dyn crate::formatter::FormatterOperations>()
                        .await
                        .map_err(Error::from_framework_transport)?
                        .int_value(query.amount, wallet.decimal_places())?
                } else {
                    amount_text(query.amount)
                };
                let leg = self
                    .prepare_transaction(
                        query.target,
                        &wallet,
                        amount,
                        query.kind,
                        TransferOption {
                            meta: query.meta,
                            confirmed: query.confirmed,
                            uuid: query.uuid,
                        },
                    )
                    .await?;
                prepared.push(leg);
            }
            atomic
                .blocks(
                    wallets
                        .values()
                        .map(|wallet| WalletTarget::Wallet(wallet))
                        .collect(),
                    async || {
                        if checked {
                            self.check_batch_debits(&wallets, &prepared).await?;
                        }
                        self.apply_transactions(wallets.values().cloned().collect(), prepared)
                            .await
                    },
                )
                .await
        })
        .await
    }
    async fn check_batch_debits(
        &self,
        wallets: &IndexMap<i64, Arc<Wallet>>,
        prepared: &[TransactionDto],
    ) -> Result<(), Error> {
        let mut totals: IndexMap<i64, String> = IndexMap::new();
        for leg in prepared {
            let current = totals.entry(leg.wallet_id).or_insert_with(|| "0".into());
            let next = self
                .math
                .add(current.clone().into(), leg.amount.clone(), None)?;
            // An earlier confirmed credit can fund a later withdrawal. Never
            // spend pending deposits or rely on a future credit to clear a debit.
            if self.math.compare(leg.amount.clone(), 0.into())? < 0 {
                let wallet = wallets
                    .get(&leg.wallet_id)
                    .ok_or_else(|| Error::runtime("Prepared debit has no locked wallet"))?;
                if self.math.compare(next.clone().into(), 0.into())? < 0 {
                    self.check_potential(wallet, &self.math.negative(next.clone().into())?, false)
                        .await?;
                }
            }
            if leg.confirmed {
                *current = next;
            }
        }
        Ok(())
    }
    async fn apply_transactions(
        &self,
        wallets: Vec<Arc<Wallet>>,
        prepared: Vec<TransactionDto>,
    ) -> Result<Vec<(String, Arc<Transaction>)>, Error> {
        let objects = prepared
            .iter()
            .map(|dto| dto as &dyn crate::transform::TransactionDtoContract)
            .collect::<Vec<_>>();
        let assistant = laravel::resolve::<dyn crate::assistant::OperationAssistant>()
            .await
            .map_err(Error::from_framework_transport)?;
        let sums: IndexMap<_, _> = assistant.sums(&objects)?.into_iter().collect();
        let result = self
            .make_transactions(&objects)
            .await?
            .into_iter()
            .map(|transaction| (transaction.uuid(), transaction))
            .collect::<Vec<_>>();
        let cast = laravel::resolve::<dyn crate::cast::WalletCast>()
            .await
            .map_err(Error::from_framework_transport)?;
        for wallet in wallets {
            let selected = cast.get_wallet(WalletTarget::Wallet(&wallet), true).await?;
            let key = crate::persistence::integer_key(selected.key().as_ref())?;
            let delta = sums.get(&key).cloned().unwrap_or_else(|| "0".into());
            self.apply_delta(&selected, delta).await?;
        }
        let dispatcher = laravel::resolve::<crate::events::DispatcherService>()
            .await
            .map_err(Error::from_framework_transport)?;
        for (_, transaction) in &result {
            dispatcher.transaction_created(transaction).await?;
        }
        Ok(result)
    }
    pub(crate) async fn transfer_commands(
        &self,
        queries: Vec<TransferCommand<'_>>,
        checked: bool,
    ) -> Result<crate::payment::PaymentTransfers, Error> {
        Box::pin(async {
            let cast = laravel::resolve::<dyn crate::cast::WalletCast>()
                .await
                .map_err(Error::from_framework_transport)?;
            let atomic = laravel::resolve::<crate::atomic::AtomicService>()
                .await
                .map_err(Error::from_framework_transport)?;
            let assistant = laravel::resolve::<dyn crate::assistant::OperationAssistant>()
                .await
                .map_err(Error::from_framework_transport)?;
            let inputs = queries.iter().map(|query| query.from).collect::<Vec<_>>();
            let selection = assistant.wallets(&inputs).await?;
            selection.require_inputs(inputs.len())?;
            let wallets: IndexMap<_, _> = selection.wallets.into_iter().collect();
            let mut prepared = Vec::with_capacity(queries.len());
            for query in queries {
                let amount = if query.unit == AmountUnit::Fractional {
                    let sender = cast.get_wallet(query.from, true).await?;
                    laravel::resolve::<dyn crate::formatter::FormatterOperations>()
                        .await
                        .map_err(Error::from_framework_transport)?
                        .int_value(query.amount, sender.decimal_places())?
                        .into()
                } else {
                    query.amount
                };
                self.check_minor(&amount)?;
                prepared.push(
                    self.preparation
                        .transfer(
                            &self.preparation_context(),
                            crate::preparation::TransferRequest {
                                from: query.from,
                                to: query.to,
                                wallets: None,
                                status: TransferStatus::Transfer,
                                amount,
                                extra: query.extra,
                            },
                        )
                        .await?,
                );
            }
            atomic
                .blocks(
                    wallets
                        .values()
                        .map(|wallet| WalletTarget::Wallet(wallet))
                        .collect(),
                    async || {
                        if checked {
                            self.check_transfers(&prepared).await?;
                        }
                        self.apply_transfers(prepared).await
                    },
                )
                .await
        })
        .await
    }
}
