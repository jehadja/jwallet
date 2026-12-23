//! Refund eligibility must still hold when the reversal is posted.
use super::*;
use crate::{models::Transfer, preparation::PreparedTransfer};
use std::collections::{BTreeMap, BTreeSet};

#[derive(db::FromRow)]
struct PurchaseIdentity {
    id: i64,
    uuid: String,
    from_id: i64,
    to_id: i64,
    deposit_id: i64,
    withdraw_id: i64,
    status: String,
}

pub(crate) async fn lock_refund(
    purchases: &[Arc<Transfer>],
    prepared: &[PreparedTransfer],
) -> Result<(), Error> {
    let mut wallets = BTreeSet::new();
    for transfer in prepared {
        wallets.insert(integer_key(transfer.from.key().as_ref())?);
        wallets.insert(integer_key(transfer.to.key().as_ref())?);
    }
    let route = configured_wallet_route().await?;
    // Lock the merchants too, in stable order, without adding them to the
    // customer's state overlay. SQLite rejects a stale snapshot on write.
    let ids: Vec<_> = wallets.into_iter().collect();
    for chunk in ids.chunks(256) {
        let rows = route
            .ledger_write()
            .await?
            .select(["id"])
            .filter(db::col("id").is_in(chunk.iter().copied()))
            .order_by(db::col("id").asc())
            .lock_for_update()
            .get::<i64>()
            .await
            .map_err(Error::from_framework_transport)?;
        if rows != chunk {
            return Err(Error::runtime("Missing refund participant"));
        }
    }
    let route = configured_transfer_route().await?;
    let mut by_id = BTreeMap::new();
    for transfer in purchases {
        if by_id
            .insert(integer_key(transfer.key().as_ref())?, transfer)
            .is_some()
        {
            return Err(Error::runtime("Duplicate refund selection"));
        }
    }
    let ids: Vec<_> = by_id.keys().copied().collect();
    for chunk in ids.chunks(256) {
        let rows = route
            .ledger_write()
            .await?
            .select([
                "id",
                "uuid",
                "from_id",
                "to_id",
                "deposit_id",
                "withdraw_id",
                "status",
            ])
            .filter(db::col("id").is_in(chunk.iter().copied()))
            .filter(db::col("deleted_at").is_null())
            .filter(db::col("status").is_in(["paid", "gift"]))
            .order_by(db::col("id").asc())
            .lock_for_update()
            .get::<PurchaseIdentity>()
            .await
            .map_err(Error::from_framework_transport)?;
        if rows.len() != chunk.len() {
            return Err(Error::runtime("Purchase is no longer refundable"));
        }
        for row in rows {
            let purchase = by_id[&row.id];
            if row.uuid != purchase.uuid()
                || row.status != purchase.status().name()
                || row.from_id != integer_key(purchase.from_key().as_ref())?
                || row.to_id != integer_key(purchase.to_key().as_ref())?
                || row.deposit_id != integer_key(purchase.linked_key("deposit_id").as_ref())?
                || row.withdraw_id != integer_key(purchase.linked_key("withdraw_id").as_ref())?
            {
                return Err(Error::runtime("Purchase changed during refund"));
            }
        }
    }
    Ok(())
}
