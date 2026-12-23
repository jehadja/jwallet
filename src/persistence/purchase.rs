//! Purchase ledger SQL operations, separate from ordinary transfers.
use crate::{
    Error,
    models::{Purchase, PurchaseAttributes, Transfer},
    state::WalletKey,
    transfer::TransferStatus,
};
use laravel::db::{self, values};
use std::sync::Arc;

// The purchase projection belongs to the selected financial connection.
async fn purchase_query(table: &str) -> Result<db::Builder, Error> {
    let selected = laravel::resolve::<crate::database::ConnectionService>()
        .await
        .map_err(Error::from_framework_transport)?;
    Ok(selected.get().table(super::physical(table)))
}

async fn table() -> Result<String, Error> {
    Ok(laravel::resolve::<Purchase>()
        .await
        .map_err(Error::from_framework_transport)?
        .get_table())
}
pub(crate) async fn record_purchase(transfer: &Transfer) -> Result<(), Error> {
    record_purchase_rows(std::iter::once(transfer)).await
}
pub(crate) async fn record_purchases(transfers: &[Arc<Transfer>]) -> Result<(), Error> {
    record_purchase_rows(transfers.iter().map(Arc::as_ref)).await
}
async fn record_purchase_rows<'a>(
    transfers: impl Iterator<Item = &'a Transfer> + Send,
) -> Result<(), Error> {
    let now = laravel::resolve::<dyn crate::clock::ClockService>()
        .await
        .map_err(Error::from_framework_transport)?
        .now()?
        .timestamp();
    let rows = transfers
        .map(|transfer| {
            Ok(values! {
                transfer_id: super::integer_key(transfer.key().as_ref())?,
                from_id: super::integer_key(transfer.from_key().as_ref())?,
                to_id: super::integer_key(transfer.to_key().as_ref())?,
                status: transfer.status().name(), created_at: now, updated_at: now
            })
        })
        .collect::<Result<Vec<_>, Error>>()?;
    purchase_query(&table().await?)
        .await?
        .upsert(
            rows,
            ["transfer_id"],
            ["from_id", "to_id", "status", "updated_at"],
        )
        .await
        .map_err(super::named_query_failure)?;
    Ok(())
}
pub(crate) async fn update_purchase_status(
    status: TransferStatus,
    ids: &[i64],
) -> Result<u64, Error> {
    if ids.is_empty() {
        return Ok(0);
    }
    let now = laravel::resolve::<dyn crate::clock::ClockService>()
        .await
        .map_err(Error::from_framework_transport)?
        .now()?
        .timestamp();
    purchase_query(&table().await?)
        .await?
        .filter(db::col("transfer_id").is_in(ids.iter().copied()))
        .update(values! {status:status.name(),updated_at:now})
        .await
        .map_err(super::named_query_failure)
}

#[derive(db::FromRow)]
struct Row {
    transfer_id: i64,
    from_id: i64,
    to_id: i64,
    status: String,
}
impl Row {
    fn model(self, table: &str) -> Result<Arc<Purchase>, Error> {
        Ok(Arc::new(Purchase::from_attributes(
            table,
            PurchaseAttributes {
                transfer_id: Some(WalletKey::Integer(self.transfer_id)),
                from_id: Some(WalletKey::Integer(self.from_id)),
                to_id: Some(WalletKey::Integer(self.to_id)),
                status: TransferStatus::from_name(&self.status)
                    .ok_or_else(|| Error::runtime("Invalid purchase status"))?,
            },
        )))
    }
}
pub(crate) async fn create(table: &str, input: PurchaseAttributes) -> Result<Arc<Purchase>, Error> {
    let now = laravel::now().timestamp();
    let key = |key: Option<WalletKey>| super::integer_key(key.as_ref());
    purchase_query(table)
        .await?
        .insert(values! {
            transfer_id:key(input.transfer_id.clone())?,from_id:key(input.from_id.clone())?,
            to_id:key(input.to_id.clone())?,status:input.status.name(),created_at:now,updated_at:now
        })
        .await
        .map_err(super::named_query_failure)?;
    Ok(Arc::new(Purchase::from_attributes(table, input)))
}
pub(crate) async fn first(table: &str) -> Result<Option<Arc<Purchase>>, Error> {
    purchase_query(table)
        .await?
        .order_by(db::col("id").asc())
        .first::<Row>()
        .await
        .map_err(super::named_query_failure)?
        .map(|row| row.model(table))
        .transpose()
}

#[derive(db::FromRow)]
pub(crate) struct Match {
    pub transfer_id: i64,
    pub from_id: i64,
    pub to_id: i64,
    pub status: String,
}
pub(crate) async fn ledger_matches(from_ids: &[i64], to_ids: &[i64]) -> Result<Vec<Match>, Error> {
    purchase_query(&table().await?)
        .await?
        .select(["transfer_id", "from_id", "to_id", "status"])
        .filter(db::col("from_id").is_in(from_ids.iter().copied()))
        .filter(db::col("to_id").is_in(to_ids.iter().copied()))
        .filter(db::col("status").is_in(["paid", "gift"]))
        .order_by(db::col("id").desc())
        .get::<Match>()
        .await
        .map_err(super::named_query_failure)
}
pub(crate) async fn transfer_matches(
    from_ids: &[i64],
    to_ids: &[i64],
) -> Result<Vec<Match>, Error> {
    transfer_matches_condition(db::col("from_id").is_in(from_ids.iter().copied()), to_ids).await
}
pub(crate) async fn transfer_matches_from_key(
    from: Option<&WalletKey>,
    to_ids: &[i64],
) -> Result<Vec<Match>, Error> {
    transfer_matches_condition(super::key_condition("from_id", from), to_ids).await
}
async fn transfer_matches_condition(
    from: db::Condition,
    to_ids: &[i64],
) -> Result<Vec<Match>, Error> {
    super::configured_transfer_route()
        .await?
        .query()
        .select((
            db::col("id").alias("transfer_id"),
            db::col("from_id"),
            db::col("to_id"),
            db::col("status"),
        ))
        .filter(from)
        .filter(db::col("to_id").is_in(to_ids.iter().copied()))
        .filter(db::col("status").is_in(["paid", "gift"]))
        .filter(db::col("deleted_at").is_null())
        .order_by(db::col("id").desc())
        .get::<Match>()
        .await
        .map_err(super::named_query_failure)
}
pub(crate) async fn load_transfers(ids: &[i64]) -> Result<Vec<Arc<Transfer>>, Error> {
    if ids.is_empty() {
        return Ok(vec![]);
    }
    let route = super::configured_transfer_route().await?;
    let rows = route
        .query()
        .filter(db::col("id").is_in(ids.iter().copied()))
        .filter(db::col("deleted_at").is_null())
        .get::<super::TransferRow>()
        .await
        .map_err(super::named_query_failure)?;
    let mut result = Vec::with_capacity(rows.len());
    for row in rows {
        result.push(row.model(&route).await?);
    }
    Ok(result)
}
pub(crate) fn integer_wallet_key(key: Option<WalletKey>) -> Result<i64, Error> {
    super::integer_key(key.as_ref())
}
