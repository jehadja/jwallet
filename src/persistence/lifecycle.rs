//! Native model deletion with the package's confirmation observers.
use super::*;
use crate::{
    atomic::AtomicService,
    models::{Transfer, WalletTarget},
};

pub(crate) async fn delete_wallet(wallet: &Wallet, force: bool) -> Result<bool, Error> {
    let state = wallet.record_state().expect("wallet state");
    if !state.exists() {
        return Ok(false);
    }
    let route = wallet_route(wallet)?;
    let query = route
        .ledger_write()
        .await?
        .filter(key_condition("id", wallet.key().as_ref()))
        .filter(wallet_identity(wallet, &route)?);
    if force {
        let changed = query
            .delete()
            .await
            .map_err(Error::from_framework_transport)?;
        if changed > 0 {
            let mut seed = state.snapshot();
            seed.exists = false;
            state.replace_seed(seed);
        }
        Ok(changed > 0)
    } else {
        let now = laravel::now();
        let changed = query
            .update(values! {deleted_at:now.timestamp(),updated_at:now.timestamp()})
            .await
            .map_err(Error::from_framework_transport)?;
        if changed > 0 {
            state.set_attribute("deleted_at", A::DateTime(now.clone()));
            state.set_attribute("updated_at", A::DateTime(now));
            state.sync_original_attribute("deleted_at");
            state.sync_original_attribute("updated_at");
        }
        Ok(changed > 0)
    }
}
pub(crate) async fn delete_transaction(transaction: &Transaction) -> Result<bool, Error> {
    if !transaction
        .record_state()
        .expect("transaction state")
        .exists()
    {
        return Ok(false);
    }
    let wallet = transaction
        .wallet()
        .await?
        .ok_or_else(named_wallet_missing)?;
    if !wallet.safe_reset_confirm(transaction).await? {
        return Ok(false);
    }
    let now = laravel::now();
    let changed = active_transaction_write(transaction)
        .await?
        .filter(db::col("confirmed").eq(false))
        .update(values! {deleted_at:now.timestamp(),updated_at:now.timestamp()})
        .await
        .map_err(Error::from_framework_transport)?;
    if changed > 0 {
        let state = transaction.record_state().expect("transaction state");
        state.set_attribute("deleted_at", A::DateTime(now.clone()));
        state.set_attribute("updated_at", A::DateTime(now));
        state.sync_original_attribute("deleted_at");
        state.sync_original_attribute("updated_at");
    }
    Ok(changed > 0)
}
pub(crate) async fn delete_transfer(transfer: &Transfer) -> Result<bool, Error> {
    if !transfer.record_state().expect("transfer state").exists() {
        return Ok(false);
    }
    let from = transfer
        .from_wallet()
        .await?
        .ok_or_else(named_wallet_missing)?;
    let to = transfer
        .to_wallet()
        .await?
        .ok_or_else(named_wallet_missing)?;
    let withdraw = transfer
        .withdraw()
        .await?
        .ok_or_else(named_wallet_missing)?;
    let deposit = transfer.deposit().await?.ok_or_else(named_wallet_missing)?;
    let now = laravel::now();
    let deleted = laravel::resolve::<AtomicService>()
        .await
        .map_err(Error::from_framework_transport)?
        .blocks(
            vec![WalletTarget::Wallet(&from), WalletTarget::Wallet(&to)],
            async || {
                // Check both cached legs and their endpoints before reversing
                // anything. A replacement row must not reset the former pair.
                let route = transfer_route(transfer)?;
                let state = transfer.record_state().expect("transfer state");
                let query = route
                    .ledger_write()
                    .await?
                    .filter(key_condition("id", transfer.key().as_ref()))
                    .filter(original_uuid(&route, state.original_attribute("uuid"))?)
                    .filter(key_condition("from_id", from.key().as_ref()))
                    .filter(key_condition("to_id", to.key().as_ref()))
                    .filter(key_condition("withdraw_id", withdraw.key().as_ref()))
                    .filter(key_condition("deposit_id", deposit.key().as_ref()))
                    .filter(db::col("deleted_at").is_null());
                if !query
                    .exists()
                    .await
                    .map_err(Error::from_framework_transport)?
                    || !from.safe_reset_confirm(&withdraw).await?
                    || !to.safe_reset_confirm(&deposit).await?
                {
                    return Ok(false);
                }
                // Preserve observer-before-delete order under the same transaction.
                let changed = query
                    .update(values! {deleted_at:now.timestamp(),updated_at:now.timestamp()})
                    .await
                    .map_err(Error::from_framework_transport)?;
                Ok(changed == 1)
            },
        )
        .await?;
    if deleted {
        let state = transfer.record_state().expect("transfer state");
        state.set_attribute("deleted_at", A::DateTime(now.clone()));
        state.set_attribute("updated_at", A::DateTime(now));
        state.sync_original_attribute("deleted_at");
        state.sync_original_attribute("updated_at");
    }
    Ok(deleted)
}
pub(crate) async fn reload_transfer(transfer: &Transfer) -> Result<(), Error> {
    let fresh = transfer_route(transfer)?
        .query()
        .filter(key_condition("id", transfer.key().as_ref()))
        .first::<TransferRow>()
        .await
        .map_err(Error::from_framework_transport)?
        .ok_or_else(named_wallet_missing)?
        .model(&transfer_route(transfer)?)
        .await?;
    let state = transfer.record_state().expect("transfer state");
    let mut seed = fresh.record_state().expect("transfer state").snapshot();
    seed.table = Some(transfer.get_table());
    seed.connection = state.configured_connection();
    state.replace_seed(seed);
    Ok(())
}
pub(crate) fn date_attribute(value: Option<A>) -> Option<laravel::time::ZonedDateTime> {
    match value {
        Some(A::DateTime(date)) => Some(date),
        Some(A::Integer(seconds)) => laravel::time::Timestamp::from_second(seconds)
            .ok()
            .map(|date| date.to_zoned_datetime(laravel::time::tz::TimeZone::UTC)),
        _ => None,
    }
}
