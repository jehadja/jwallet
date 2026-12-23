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
// Keep the disjunction below SQLite's expression-depth ceiling. Restrict
// each lookup to actual customer/receiver pairs, then return at most one
// row per status per pair. The ledger uses its own ID for recency.
const PAIR_CHUNK: usize = 256;

fn latest_ids(query: db::Builder, pairs: &[(i64, i64)]) -> db::Builder {
    query
        .select([db::col("id").max()])
        .filter(db::any(pairs.iter().map(|&(from, to)| {
            db::col("from_id").eq(from) & db::col("to_id").eq(to)
        })))
        .filter(db::col("status").is_in(["paid", "gift"]))
        .group_by(["from_id", "to_id", "status"])
}

pub(crate) async fn ledger_matches(pairs: &[(i64, i64)]) -> Result<Vec<Match>, Error> {
    let query = purchase_query(&table().await?).await?;
    let mut result = Vec::new();
    for chunk in pairs.chunks(PAIR_CHUNK) {
        let ids = latest_ids(query.clone(), chunk);
        result.extend(
            query
                .clone()
                .select(["transfer_id", "from_id", "to_id", "status"])
                .filter(db::col("id").is_in(ids))
                .order_by(db::col("id").desc())
                .get::<Match>()
                .await
                .map_err(super::named_query_failure)?,
        );
    }
    Ok(result)
}
pub(crate) async fn transfer_matches(pairs: &[(i64, i64)]) -> Result<Vec<Match>, Error> {
    let query = super::configured_transfer_route().await?.query();
    let mut result = Vec::new();
    for chunk in pairs.chunks(PAIR_CHUNK) {
        let ids = latest_ids(query.clone().filter(db::col("deleted_at").is_null()), chunk);
        result.extend(
            query
                .clone()
                .select((
                    db::col("id").alias("transfer_id"),
                    db::col("from_id"),
                    db::col("to_id"),
                    db::col("status"),
                ))
                .filter(db::col("id").is_in(ids))
                .order_by(db::col("id").desc())
                .get::<Match>()
                .await
                .map_err(super::named_query_failure)?,
        );
    }
    Ok(result)
}
/// Only hydrate transfers that can be returned. On a single receiver the index
/// and LIMIT let the server stop as soon as the newest eligible rows are found.
/// Drop the cursor before running any model factories or relation queries.
pub(crate) async fn refund_candidates(
    from: Option<&WalletKey>,
    mut quantities: std::collections::BTreeMap<i64, u64>,
    gifts: bool,
) -> Result<Vec<Arc<Transfer>>, Error> {
    use laravel::stream::TryStreamExt;
    quantities.retain(|_, count| *count != 0);
    let route = super::configured_transfer_route().await?;
    let mut selected = Vec::new();
    let ids = quantities.keys().copied().collect::<Vec<_>>();
    for chunk in ids.chunks(super::repositories::BIND_BUDGET) {
        let mut query = route
            .query()
            .filter(super::key_condition("from_id", from))
            .filter(db::col("to_id").is_in(chunk.iter().copied()))
            .filter(if gifts {
                db::col("status").is_in(["paid", "gift"])
            } else {
                db::col("status").eq("paid")
            })
            .filter(db::col("deleted_at").is_null())
            .order_by(db::col("id").desc());
        if let [id] = chunk {
            query = query.limit(quantities[id].min(i64::MAX as u64));
        }
        let mut remaining = chunk.len();
        let mut rows = query.cursor::<super::TransferRow>();
        while let Some(row) = rows.try_next().await.map_err(super::named_query_failure)? {
            let Some(count) = quantities.get_mut(&row.base.to_id) else {
                continue;
            };
            if *count != 0 {
                selected.push(row);
                *count -= 1;
                if *count == 0 {
                    remaining -= 1;
                    if remaining == 0 {
                        break;
                    }
                }
            }
        }
    }
    let mut transfers = Vec::with_capacity(selected.len());
    for row in selected {
        transfers.push(row.model(&route).await?);
    }
    Ok(transfers)
}

/// Mirror the source's eager load of deposit and withdraw.wallet, including
/// loaded-but-missing relations. The refund caller reports missing links in
/// basket order and never substitutes the current customer for the original.
pub(crate) async fn load_refund_relations(transfers: &[Arc<Transfer>]) -> Result<(), Error> {
    use std::collections::HashMap;
    if transfers.is_empty() {
        return Ok(());
    }
    let mut groups = indexmap::IndexMap::<Option<String>, Vec<&Transfer>>::new();
    for transfer in transfers {
        let parent = transfer
            .record_state()
            .expect("transfer state")
            .configured_connection();
        groups.entry(parent).or_default().push(transfer);
    }
    let factories = laravel::resolve::<crate::records::ConfiguredRecordFactories>()
        .await
        .map_err(Error::from_framework_transport)?;
    for (parent, group) in groups {
        let route = super::route::configured_transaction_route_on(parent.as_deref()).await?;
        let mut keys = indexmap::IndexSet::new();
        for transfer in &group {
            keys.extend(transfer.linked_key("withdraw_id"));
            keys.extend(transfer.linked_key("deposit_id"));
        }
        let mut legs = HashMap::with_capacity(keys.len());
        for chunk in keys
            .into_iter()
            .collect::<Vec<_>>()
            .chunks(super::repositories::BIND_BUDGET)
        {
            let rows =
                super::transaction_query_on(&crate::models::TransactionQuery::default(), &route)
                    .filter(db::col("id").is_in(chunk.iter().map(super::key_binding)))
                    .get::<super::TransactionRow>()
                    .await
                    .map_err(Error::from_framework_transport)?;
            for row in rows {
                let id = WalletKey::Integer(row.base.id);
                legs.insert(id, super::hydrate_transaction(row, &factories, &route)?);
            }
        }
        let mut withdrawals = Vec::with_capacity(group.len());
        for transfer in group {
            let withdraw = transfer
                .linked_key("withdraw_id")
                .and_then(|id| legs.get(&id))
                .cloned();
            let deposit = transfer
                .linked_key("deposit_id")
                .and_then(|id| legs.get(&id))
                .cloned();
            withdrawals.extend(withdraw.clone());
            transfer.set_transaction_relations(withdraw, deposit);
        }
        super::load_transaction_wallets(&withdrawals).await?;
    }
    Ok(())
}

pub(crate) async fn load_transfers(ids: &[i64]) -> Result<Vec<Arc<Transfer>>, Error> {
    if ids.is_empty() {
        return Ok(vec![]);
    }
    let route = super::configured_transfer_route().await?;
    let mut result = Vec::with_capacity(ids.len());
    for chunk in ids.chunks(super::repositories::BIND_BUDGET) {
        let rows = route
            .query()
            .filter(db::col("id").is_in(chunk.iter().copied()))
            .filter(db::col("deleted_at").is_null())
            .get::<super::TransferRow>()
            .await
            .map_err(super::named_query_failure)?;
        for row in rows {
            result.push(row.model(&route).await?);
        }
    }
    Ok(result)
}
pub(crate) fn integer_wallet_key(key: Option<WalletKey>) -> Result<i64, Error> {
    super::integer_key(key.as_ref())
}
