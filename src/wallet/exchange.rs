//! Currency exchange has its own rate, fee and rounding equations.
use super::{WalletService, commerce::PreparedTransfer};
use crate::{
    Error, MinorAmount,
    models::{TransactionType, Transfer, Wallet, WalletTarget},
    transfer::{TransferExtra, TransferStatus},
};
use std::sync::Arc;
impl WalletService {
    pub(crate) async fn exchange_operation(
        &self,
        from: &Wallet,
        to: WalletTarget<'_>,
        amount: MinorAmount,
        extra: Option<TransferExtra>,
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
                .block(WalletTarget::Wallet(from), async || {
                    let amount = match amount {
                        MinorAmount::Integer(value) => value.to_string(),
                        MinorAmount::Text(value) => value,
                    };
                    if !force {
                        self.check_potential_for(WalletTarget::Wallet(from), &amount, false)
                            .await?;
                        return Box::pin(self.exchange_operation(
                            from,
                            to,
                            amount.into(),
                            extra,
                            true,
                        ))
                        .await
                        .map(crate::database::OrdinaryValue::new);
                    }
                    let (withdraw_option, deposit_option, uuid, extra) =
                        self.transfer_options(extra)?;
                    let fee = laravel::resolve::<dyn crate::pricing::TaxPolicy>()
                        .await
                        .map_err(Error::from_framework_transport)?
                        .get_fee(to, amount.clone().into())
                        .await?;
                    let sender = cast.get_wallet(WalletTarget::Wallet(from), true).await?;
                    let receiver = cast.get_wallet(to, true).await?;
                    let rate = laravel::resolve::<dyn crate::exchange::ExchangeConverter>()
                        .await
                        .map_err(Error::from_framework_transport)?
                        .convert_to(&sender.currency(), &receiver.currency(), 1.into())
                        .await?;
                    let withdraw = self
                        .prepare_transaction(
                            WalletTarget::Wallet(from),
                            &sender,
                            self.math
                                .add(amount.clone().into(), fee.clone().into(), None)?,
                            TransactionType::Withdraw,
                            withdraw_option,
                        )
                        .await?;
                    let deposit = self
                        .prepare_transaction(
                            to,
                            &receiver,
                            self.math.floor(
                                self.math.mul(amount.into(), rate.into(), Some(1))?.into(),
                            )?,
                            TransactionType::Deposit,
                            deposit_option,
                        )
                        .await?;
                    let prepared = PreparedTransfer {
                        from: sender,
                        to: receiver,
                        withdraw,
                        deposit,
                        discount: 0,
                        fee,
                        status: TransferStatus::Exchange,
                        uuid,
                        extra,
                    };
                    self.apply_transfers(vec![prepared])
                        .await?
                        .into_iter()
                        .next()
                        .map(|(_, transfer)| crate::database::OrdinaryValue::new(transfer))
                        .ok_or_else(|| Error::runtime("Empty exchange result"))
                })
                .await
                .map(crate::database::OrdinaryValue::into_inner)
        })
        .await
    }
}
