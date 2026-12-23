//! Opt-in recovery for requests whose first response may have been lost.
use super::*;
use crate::{
    atomic::AtomicService,
    database::{ConnectionService, OrdinaryValue},
    models::{Transfer, WalletTarget},
    transfer::{Extra, TransferExtra, TransferLegInput, TransferStatus},
};

impl WalletService {
    /// Post one ordinary transfer, or retrieve the original for an identical retry.
    ///
    /// Persist a unique operation UUID in the calling application before sending
    /// the request. Reauthorize both persisted wallets on every call. The UUID
    /// is the transfer's unique SQL key. Its extra data binds both wallets, the
    /// exact amount text and metadata. Keep this record for the retry lifetime.
    /// This method owns the outer transaction. A concurrent loser can receive a
    /// database conflict and should reconcile using the same key.
    pub async fn transfer_once(
        &self,
        from: &Wallet,
        to: &Wallet,
        amount: impl Into<crate::MinorAmount>,
        operation: laravel::str::Uuid,
        metadata: Option<crate::Metadata>,
    ) -> Result<Arc<Transfer>, Error> {
        let connection = laravel::resolve::<ConnectionService>()
            .await
            .map_err(Error::from_framework_transport)?;
        if connection.get().in_transaction() || !from.exists() || !to.exists() || operation.is_nil()
        {
            return Err(Error::runtime(
                "transfer_once requires persisted wallets, a nonzero UUID and its own transaction",
            ));
        }
        let amount = match amount.into() {
            crate::MinorAmount::Integer(value) => value.to_string(),
            crate::MinorAmount::Text(value) => value,
        };
        self.check_minor_text(&amount)?;
        let key = operation.to_string();
        let request = serde_json::json!({"jwallet_transfer_once": 1, "from": from.uuid(), "to": to.uuid(),
            "amount": amount, "metadata": metadata});
        let atomic = laravel::resolve::<AtomicService>()
            .await
            .map_err(Error::from_framework_transport)?;
        let (sender, receiver) = (WalletTarget::Wallet(from), WalletTarget::Wallet(to));
        atomic
            .blocks(vec![sender, receiver], async || {
                let transfer = match crate::persistence::operation_by_uuid(&key).await? {
                    Some(original) => original,
                    None => {
                        let extra = Extra {
                            deposit: metadata.clone().map(TransferLegInput::Metadata),
                            withdraw: metadata.map(TransferLegInput::Metadata),
                            uuid: Some(key.clone()),
                            extra: Some(request.clone()),
                        };
                        self.transfer(
                            sender,
                            receiver,
                            amount,
                            Some(TransferExtra::Options(Box::new(extra))),
                        )
                        .await?
                    }
                };
                if transfer.uuid() != key
                    || transfer.deleted_at().is_some()
                    || transfer.status() != TransferStatus::Transfer
                    || transfer.from_key() != from.key()
                    || transfer.to_key() != to.key()
                    || transfer.extra().as_ref() != Some(&request)
                {
                    return Err(Error::from_parts(
                        crate::ErrorKind::OperationConflict,
                        "Operation UUID does not match this transfer",
                        "0",
                        crate::ErrorOrigin::Package,
                        None,
                    ));
                }
                Ok(OrdinaryValue::new(transfer))
            })
            .await
            .map(OrdinaryValue::into_inner)
    }
}
