//! SQL persistence for configured wallet and ledger records.
use crate::{
    Error, Metadata,
    config::WalletTables,
    models::{Transaction, Wallet},
    records::{
        AttributeValue as A, Attributes, ConfiguredRecordFactories, RecordSeed,
        TransactionRecordState, WalletRecordState,
    },
    state::WalletKey,
};
use laravel::db::{self, values};
use std::sync::Arc;
mod route;
pub(crate) use route::{
    NativeRoute, configured_wallet_route as route_for_wallet_class, transaction_route, wallet_route,
};
use route::{
    configured_transaction_route, configured_transfer_route, configured_wallet_route,
    transfer_route,
};

pub fn tables() -> WalletTables {
    laravel::config().section::<WalletTables>().clone()
}
pub fn wallet_table() -> String {
    tables().wallet
}
pub fn transaction_table() -> String {
    tables().transaction
}
pub fn transfer_table() -> String {
    tables().transfer
}
pub fn physical(table: &str) -> String {
    tables().physical(table)
}

fn key_condition(column: &str, key: Option<&WalletKey>) -> db::Condition {
    match key {
        None => db::col(column).is_null(),
        Some(WalletKey::Integer(value)) => db::col(column).eq(*value),
        Some(WalletKey::Text(value)) => db::col(column).eq(value.clone()),
    }
}

pub fn key_value(value: &WalletKey) -> A {
    match value {
        WalletKey::Integer(n) => A::Integer(*n),
        WalletKey::Text(s) => A::Text(s.clone()),
    }
}
pub(crate) fn integer_key(key: Option<&WalletKey>) -> Result<i64, Error> {
    match key {
        Some(WalletKey::Integer(n)) => Ok(*n),
        Some(WalletKey::Text(s)) => s
            .parse()
            .map_err(|_| Error::runtime("Expected an integer record key")),
        None => Err(Error::from_parts(
            crate::ErrorKind::ModelNotFound,
            "Model not found",
            "404",
            crate::ErrorOrigin::Package,
            None,
        )),
    }
}
pub fn text(attrs: &Attributes, name: &str) -> String {
    match attrs.iter().find(|(key, _)| key == name).map(|(_, v)| v) {
        Some(A::Text(s)) => s.clone(),
        Some(A::Integer(n)) => n.to_string(),
        _ => String::new(),
    }
}
fn metadata(attrs: &Attributes, name: &str) -> Option<Metadata> {
    match attrs.iter().find(|(key, _)| key == name).map(|(_, v)| v) {
        Some(A::Json(value)) => Some(value.clone()),
        Some(A::Text(value)) => crate::json::decode_metadata(value).ok(),
        _ => None,
    }
}
fn integer(attrs: &Attributes, name: &str, default: i64) -> i64 {
    match attrs.iter().find(|(key, _)| key == name).map(|(_, v)| v) {
        Some(A::Integer(n)) => *n,
        _ => default,
    }
}

#[derive(db::FromRow)]
struct WalletRow {
    id: i64,
    holder_type: String,
    holder_id: i64,
    name: String,
    slug: String,
    uuid: String,
    description: Option<String>,
    meta: Option<db::Json<crate::json::LiteralMetadata>>,
    balance: String,
    decimal_places: i64,
    created_at: Option<laravel::time::Timestamp>,
    updated_at: Option<laravel::time::Timestamp>,
    deleted_at: Option<laravel::time::Timestamp>,
}
impl WalletRow {
    fn seed(self, route: &NativeRoute) -> RecordSeed {
        let attributes = vec![
            ("id".into(), A::Integer(self.id)),
            ("holder_type".into(), A::Text(self.holder_type)),
            ("holder_id".into(), A::Integer(self.holder_id)),
            ("name".into(), A::Text(self.name)),
            ("slug".into(), A::Text(self.slug)),
            ("uuid".into(), A::Text(self.uuid)),
            (
                "description".into(),
                self.description.map(A::Text).unwrap_or(A::Null),
            ),
            // Native JSON decoding is backend-independent; expose its SQL-facing text
            // representation separately from the parsed model accessor.
            (
                "meta".into(),
                self.meta
                    .map(|value| A::Text(value.0.0.to_string()))
                    .unwrap_or(A::Null),
            ),
            ("balance".into(), A::Text(self.balance)),
            ("decimal_places".into(), A::Integer(self.decimal_places)),
            (
                "created_at".into(),
                self.created_at
                    .map(|date| {
                        A::DateTime(date.to_zoned_datetime(laravel::time::tz::TimeZone::UTC))
                    })
                    .unwrap_or(A::Null),
            ),
            (
                "updated_at".into(),
                self.updated_at
                    .map(|date| {
                        A::DateTime(date.to_zoned_datetime(laravel::time::tz::TimeZone::UTC))
                    })
                    .unwrap_or(A::Null),
            ),
            (
                "deleted_at".into(),
                self.deleted_at
                    .map(|date| {
                        A::DateTime(date.to_zoned_datetime(laravel::time::tz::TimeZone::UTC))
                    })
                    .unwrap_or(A::Null),
            ),
        ];
        RecordSeed {
            table: Some(route.table.clone()),
            key: Some(WalletKey::Integer(self.id)),
            exists: true,
            original: attributes.clone(),
            attributes,
            connection: route.metadata.connection.clone(),
        }
    }
}

pub async fn wallet_from_seed(mut seed: RecordSeed) -> Result<Arc<Wallet>, Error> {
    let factories = laravel::resolve::<ConfiguredRecordFactories>()
        .await
        .map_err(Error::from_framework_transport)?;
    let factory = factories.wallet_factory();
    let metadata = factory.route();
    let identity = metadata.model_identity.clone();
    route::apply_metadata(&mut seed, metadata);
    let mut wallet =
        Wallet::from_record(factory.make(Arc::new(WalletRecordState::from_seed(seed)))?);
    if let Some(identity) = identity {
        wallet = wallet.with_model_identity(identity)?;
    }
    Ok(Arc::new(wallet))
}

pub async fn find_wallet(
    kind: &str,
    key: Option<&WalletKey>,
    slug: &str,
    with_deleted: bool,
) -> Result<Option<Arc<Wallet>>, Error> {
    find_wallet_on(kind, key, slug, with_deleted, None).await
}
pub(crate) async fn find_wallet_on(
    kind: &str,
    key: Option<&WalletKey>,
    slug: &str,
    with_deleted: bool,
    parent: Option<&str>,
) -> Result<Option<Arc<Wallet>>, Error> {
    let route = route::configured_wallet_route_on(parent).await?;
    let mut query = route
        .query()
        .filter(db::col("holder_type").eq(kind))
        .filter(key_condition("holder_id", key))
        .filter(db::col("slug").eq(slug));
    if !with_deleted {
        query = query.filter(db::col("deleted_at").is_null());
    }
    match query
        .first::<WalletRow>()
        .await
        .map_err(Error::from_framework_transport)?
    {
        Some(row) => Ok(Some(wallet_from_seed(row.seed(&route)).await?)),
        None => Ok(None),
    }
}
pub async fn find_wallet_by_id(key: Option<&WalletKey>) -> Result<Option<Arc<Wallet>>, Error> {
    find_wallet_by_id_on(key, None).await
}
pub(crate) async fn find_wallet_by_id_on(
    key: Option<&WalletKey>,
    parent: Option<&str>,
) -> Result<Option<Arc<Wallet>>, Error> {
    let route = route::configured_wallet_route_on(parent).await?;
    match route
        .query()
        .filter(key_condition("id", key))
        .filter(db::col("deleted_at").is_null())
        .first::<WalletRow>()
        .await
        .map_err(Error::from_framework_transport)?
    {
        Some(row) => Ok(Some(wallet_from_seed(row.seed(&route)).await?)),
        None => Ok(None),
    }
}

async fn required_wallet(
    query: db::Builder,
    route: &route::NativeRoute,
) -> Result<Arc<Wallet>, Error> {
    match query
        .first::<WalletRow>()
        .await
        .map_err(named_query_failure)?
    {
        Some(row) => wallet_from_seed(row.seed(route)).await,
        None => {
            // Match the SDK's first_or_fail boundary: construct its public typed
            // missing-model error only after the real configured query returned no row.
            let model = route
                .metadata
                .model_identity
                .as_ref()
                .map(crate::records::ModelIdentity::rust_name)
                .unwrap_or(std::any::type_name::<crate::records::BaseWalletRecord>());
            let previous =
                Error::infrastructure(laravel::model::ModelNotFound { model, key: None }.into());
            Err(Error::from_parts(
                crate::ErrorKind::ModelNotFound,
                previous.message(),
                "2048",
                crate::ErrorOrigin::Package,
                Some(previous.clone()),
            ))
        }
    }
}
pub async fn get_wallet_by_id(id: i64) -> Result<Arc<Wallet>, Error> {
    let route = configured_wallet_route().await?;
    required_wallet(
        route
            .query()
            .filter(db::col("id").eq(id))
            .filter(db::col("deleted_at").is_null()),
        &route,
    )
    .await
}
pub async fn get_wallet_by_uuid(uuid: &str) -> Result<Arc<Wallet>, Error> {
    let route = configured_wallet_route().await?;
    required_wallet(
        route
            .query()
            .filter(db::col("uuid").eq(uuid::text_on(uuid, route.connection.driver())?))
            .filter(db::col("deleted_at").is_null()),
        &route,
    )
    .await
}
pub async fn get_wallet_by_slug(
    holder_type: &str,
    holder_id: Option<&WalletKey>,
    slug: &str,
) -> Result<Arc<Wallet>, Error> {
    let route = configured_wallet_route().await?;
    required_wallet(
        route
            .query()
            .filter(db::col("holder_type").eq(holder_type))
            .filter(key_condition("holder_id", holder_id))
            .filter(db::col("slug").eq(slug))
            .filter(db::col("deleted_at").is_null()),
        &route,
    )
    .await
}

/// One configured SQL query for existing default wallets of a holder class.
pub async fn find_default_wallets(
    holder_type: &str,
    holder_ids: &[WalletKey],
) -> Result<Vec<Arc<Wallet>>, Error> {
    if holder_ids.is_empty() {
        return Ok(Vec::new());
    }
    let route = configured_wallet_route().await?;
    let keys = holder_ids
        .iter()
        .map(|key| match key {
            WalletKey::Integer(value) => db::Value::BigInteger(Some(*value)),
            WalletKey::Text(value) => db::Value::Text(Some(value.clone().into())),
        })
        .collect::<Vec<_>>();
    let slug = laravel::config()
        .section::<crate::config::WalletDefaults>()
        .slug
        .clone();
    let rows = route
        .query()
        .filter(db::col("holder_type").eq(holder_type))
        .filter(db::col("holder_id").is_in(keys))
        .filter(db::col("slug").eq(slug))
        .filter(db::col("deleted_at").is_null())
        .get::<WalletRow>()
        .await
        .map_err(named_query_failure)?;
    let mut wallets = Vec::with_capacity(rows.len());
    for row in rows {
        wallets.push(wallet_from_seed(row.seed(&route)).await?);
    }
    Ok(wallets)
}

fn key_binding(key: &WalletKey) -> db::Value<'static> {
    match key {
        WalletKey::Integer(value) => db::Value::BigInteger(Some(*value)),
        WalletKey::Text(value) => db::Value::Text(Some(value.clone().into())),
    }
}

async fn load_transaction_wallets(transactions: &[Arc<Transaction>]) -> Result<(), Error> {
    let mut groups: indexmap::IndexMap<Option<String>, Vec<Arc<Transaction>>> =
        indexmap::IndexMap::new();
    for transaction in transactions {
        groups
            .entry(
                transaction
                    .record_state()
                    .expect("transaction state")
                    .configured_connection(),
            )
            .or_default()
            .push(transaction.clone());
    }
    for (parent, records) in groups {
        let mut keys = indexmap::IndexMap::new();
        for transaction in &records {
            if let Some(key) = transaction.wallet_key() {
                keys.insert(key, ());
            }
        }
        let mut wallets = std::collections::HashMap::new();
        if !keys.is_empty() {
            let route = route::configured_wallet_route_on(parent.as_deref()).await?;
            let values = keys.keys().map(key_binding);
            let rows = route
                .query()
                .filter(db::col("id").is_in(values))
                .filter(db::col("deleted_at").is_null())
                .get::<WalletRow>()
                .await
                .map_err(Error::from_framework_transport)?;
            for row in rows {
                let wallet = wallet_from_seed(row.seed(&route)).await?;
                if let Some(key) = wallet.key() {
                    wallets.insert(key, wallet);
                }
            }
        }
        for transaction in records {
            transaction.set_wallet_relation(
                transaction
                    .wallet_key()
                    .and_then(|key| wallets.get(&key).cloned()),
            );
        }
    }
    Ok(())
}

// A rolled-back INSERT must not leave a retained holder pointing to a
// nonexistent wallet. A discarded savepoint drops this guard independently.
struct PendingWalletInsert<F: Fn() -> bool> {
    state: Arc<WalletRecordState>,
    before: Option<RecordSeed>,
    committed: F,
}
impl<F: Fn() -> bool> Drop for PendingWalletInsert<F> {
    fn drop(&mut self) {
        if !(self.committed)()
            && let Some(seed) = self.before.take()
        {
            self.state.replace_seed(seed);
        }
    }
}

// A reused primary key must never let a retained model write to the new row.
// Match the original UUID even when the caller changed the in-memory value.
fn original_uuid(route: &NativeRoute, original: Option<A>) -> Result<db::Condition, Error> {
    let Some(A::Text(uuid)) = original else {
        return Err(Error::runtime("Missing persisted record UUID"));
    };
    Ok(db::col("uuid").eq(uuid::text_on(uuid, route.connection.driver())?))
}

pub(crate) fn original_holder(wallet: &Wallet) -> Result<db::Condition, Error> {
    let state = wallet.record_state().expect("wallet state");
    let Some(A::Text(kind)) = state.original_attribute("holder_type") else {
        return Err(Error::runtime("Missing persisted holder type"));
    };
    let id = match state.original_attribute("holder_id") {
        Some(A::Integer(id)) => id,
        Some(A::Text(id)) => id
            .parse()
            .map_err(|_| Error::runtime("Invalid persisted holder ID"))?,
        _ => return Err(Error::runtime("Missing persisted holder ID")),
    };
    Ok(db::all([
        db::col("holder_type").eq(kind),
        db::col("holder_id").eq(id),
    ]))
}

fn wallet_identity(wallet: &Wallet, route: &NativeRoute) -> Result<db::Condition, Error> {
    let state = wallet.record_state().expect("wallet state");
    let deleted = match state.original_attribute("deleted_at") {
        None | Some(A::Null) => db::col("deleted_at").is_null(),
        _ => db::col("deleted_at").is_not_null(),
    };
    Ok(db::all([
        original_uuid(route, state.original_attribute("uuid"))?,
        original_holder(wallet)?,
        deleted,
    ]))
}

async fn update_wallet(query: db::Builder, changes: db::Values) -> Result<(), Error> {
    let changed = query
        .update(changes)
        .await
        .map_err(Error::from_framework_transport)?;
    // Some drivers count only changed rows on an idempotent save.
    if changed == 0
        && !query
            .exists()
            .await
            .map_err(Error::from_framework_transport)?
    {
        return Err(Error::runtime("Wallet identity or deletion state changed"));
    }
    Ok(())
}

pub async fn save_wallet(wallet: &Wallet) -> Result<bool, Error> {
    if !wallet.exists() && wallet.key().is_some() {
        let locks = laravel::resolve::<crate::lock::LockService>()
            .await
            .map_err(Error::from_framework_transport)?;
        return locks
            .wallet_block(&wallet.uuid(), async || save_wallet_row(wallet).await)
            .await;
    }
    save_wallet_row(wallet).await
}

async fn save_wallet_row(wallet: &Wallet) -> Result<bool, Error> {
    let state = wallet
        .record_state()
        .expect("wallet always owns record state");
    let seed = state.snapshot();
    let route = wallet_route(wallet)?;
    let now = laravel::now().timestamp();
    let meta = metadata(&seed.attributes, "meta");
    let balance = text(&seed.attributes, "balance");
    let name = text(&seed.attributes, "name");
    let slug = text(&seed.attributes, "slug");
    let uuid = text(&seed.attributes, "uuid");
    let decimal_places = integer(&seed.attributes, "decimal_places", 2);
    if seed.exists {
        // Retained balances intentionally stay at their original value until commit.
        // Updating only dirty attributes prevents a metadata save from overwriting
        // an already staged balance in the surrounding native transaction.
        let mut updates = db::Values::new().set("updated_at", now);
        for (column, value) in &seed.attributes {
            if seed
                .original
                .iter()
                .find(|(name, _)| name == column)
                .is_none_or(|(_, original)| original != value)
            {
                updates = updates.set(
                    column,
                    crate::repository::attribute_expression_on(
                        column,
                        value.clone(),
                        route.connection.driver(),
                    )?,
                );
            }
        }
        let original_key = seed
            .original
            .iter()
            .find(|(name, _)| name == "id")
            .and_then(|(_, value)| match value {
                A::Integer(value) => Some(WalletKey::Integer(*value)),
                A::Text(value) => Some(WalletKey::Text(value.clone())),
                _ => None,
            })
            .or_else(|| seed.key.clone());
        let query = route
            .ledger_write()
            .await?
            .filter(key_condition("id", original_key.as_ref()))
            .filter(wallet_identity(wallet, &route)?);
        update_wallet(query, updates).await?;
        state.set_attribute(
            "updated_at",
            A::DateTime(now.to_zoned_datetime(laravel::time::tz::TimeZone::UTC)),
        );
        state.sync_original();
    } else {
        let holder_type = text(&seed.attributes, "holder_type");
        let holder_id = integer(&seed.attributes, "holder_id", 0);
        // force_delete retains the original model identity. A later save must
        // restore that exact key or surviving ledger rows lose their wallet.
        let original = |column: &str| {
            seed.original
                .iter()
                .find(|(name, _)| name == column)
                .map(|(_, value)| value)
        };
        let restored_id = match original("id") {
            Some(A::Integer(id)) if *id > 0 && seed.key == Some(WalletKey::Integer(*id)) => {
                for column in ["uuid", "holder_type", "holder_id"] {
                    if !seed
                        .attributes
                        .iter()
                        .any(|(name, value)| name == column && original(column) == Some(value))
                    {
                        return Err(Error::runtime(
                            "Cannot restore a wallet with changed ownership or UUID",
                        ));
                    }
                }
                Some(*id)
            }
            None | Some(A::Null) => None,
            _ => {
                return Err(Error::runtime(
                    "Cannot restore a wallet with a changed or invalid key",
                ));
            }
        };
        // A forced delete can cascade to the ledger. Only surviving confirmed
        // entries back a restored balance, even if a stale model still holds money.
        let balance = if restored_id.is_some() {
            let ledger =
                route::configured_transaction_route_on(route.metadata.connection.as_deref())
                    .await?;
            if ledger.connection.name() != route.connection.name() {
                return Err(Error::connection_mismatch());
            }
            let amount = wallet.available_balance().await?;
            laravel::resolve::<crate::bookkeeper::BookkeeperService>()
                .await
                .map_err(Error::from_framework_transport)?
                .forget(wallet)
                .await?;
            amount
        } else {
            balance
        };
        let created_at = match (restored_id, original("created_at")) {
            (Some(_), Some(A::DateTime(created))) => created.timestamp(),
            _ => now,
        };
        let row = values! {
            holder_type: holder_type, holder_id: holder_id, name: name, slug: slug, uuid: uuid::text_on(uuid,route.connection.driver())?,
            meta: meta, balance: balance.clone(), decimal_places: decimal_places, created_at: created_at, updated_at: now
        };
        let id = match restored_id {
            Some(id) => {
                // Plain INSERT makes collisions fail atomically across every driver.
                // Never update an occupant or silently choose a different key.
                route
                    .query()
                    .insert(row.set("id", id))
                    .await
                    .map_err(Error::from_framework_transport)?;
                id
            }
            None => route
                .query()
                .insert_get_id(row, "id")
                .await
                .map_err(Error::from_framework_transport)?,
        };
        if let Some(scope) = route.connection.transaction_scope() {
            let guard = PendingWalletInsert {
                state: state.clone(),
                before: Some(seed),
                committed: move || scope.is_committed(),
            };
            route
                .connection
                .after_commit(move || async move {
                    drop(guard);
                    Ok(())
                })
                .await
                .map_err(Error::from_framework_transport)?;
        }
        if restored_id.is_some() {
            state.set_attribute("balance", A::Text(balance));
        }
        state.set_attribute(
            "created_at",
            A::DateTime(created_at.to_zoned_datetime(laravel::time::tz::TimeZone::UTC)),
        );
        state.set_attribute(
            "updated_at",
            A::DateTime(now.to_zoned_datetime(laravel::time::tz::TimeZone::UTC)),
        );
        state.mark_persisted(WalletKey::Integer(id));
    }
    Ok(true)
}

pub async fn read_balance(wallet: &Wallet) -> Result<String, Error> {
    read_wallet_balance(wallet, false).await
}

pub(crate) async fn read_wallet_balance(wallet: &Wallet, posting: bool) -> Result<String, Error> {
    if !wallet.exists() {
        return Ok("0".into());
    }
    let route = wallet_route(wallet)?;
    let state = wallet.record_state().expect("wallet state");
    let mut query = route
        .query()
        .use_write_connection()
        .filter(key_condition("id", wallet.key().as_ref()))
        .filter(original_uuid(&route, state.original_attribute("uuid"))?)
        .filter(original_holder(wallet)?)
        .select(["balance"]);
    if posting && route.connection.in_transaction() {
        query = query.lock_for_update();
    }
    query
        .first::<String>()
        .await
        .map_err(Error::from_framework_transport)?
        .ok_or_else(|| Error::runtime("Wallet row disappeared"))
}

pub async fn write_balance(wallet: &Wallet, balance: &str) -> Result<(), Error> {
    let route = wallet_route(wallet)?;
    let query = route
        .ledger_write()
        .await?
        .filter(key_condition("id", wallet.key().as_ref()))
        .filter(wallet_identity(wallet, &route)?);
    update_wallet(
        query,
        values! { balance: balance, updated_at: laravel::now().timestamp() },
    )
    .await
}

pub async fn create_transaction(
    dto: crate::transform::TransactionDto,
) -> Result<Arc<Transaction>, Error> {
    let transformer = laravel::resolve::<dyn crate::transform::TransactionDtoTransformer>()
        .await
        .map_err(Error::from_framework_transport)?;
    let mut attrs = transformer.extract(&dto)?;
    for (column, value) in &mut attrs {
        if column == "amount" {
            *value = transaction_attributes::canonical_amount(value.clone())?;
        }
    }
    let factory = laravel::resolve::<dyn crate::records::TransactionRecordFactory>()
        .await
        .map_err(Error::from_framework_transport)?;
    let mut seed = RecordSeed {
        connection: None,
        table: Some(transaction_table()),
        key: None,
        exists: false,
        original: vec![],
        attributes: attrs,
    };
    route::apply_metadata(&mut seed, factory.route());
    let transaction = Arc::new(Transaction::from_record(
        factory.make(Arc::new(TransactionRecordState::from_seed(seed)))?,
    ));
    let route = transaction_route(&transaction)?;
    let state = transaction.record_state().expect("transaction state");
    let mut values = db::Values::new();
    for (column, value) in state.snapshot().attributes {
        values = values.set(
            &column,
            transaction_attributes::binding_on(&column, value, route.connection.driver())?,
        );
    }
    let id = route
        .ledger_write()
        .await?
        .insert_get_id(values, "id")
        .await
        .map_err(Error::from_framework_transport)?;
    state.mark_persisted(WalletKey::Integer(id));
    Ok(transaction)
}

pub async fn transaction_by_id(key: Option<&WalletKey>) -> Result<Option<Arc<Transaction>>, Error> {
    transaction_by_id_on(key, None).await
}
pub(crate) async fn transaction_by_id_on(
    key: Option<&WalletKey>,
    parent: Option<&str>,
) -> Result<Option<Arc<Transaction>>, Error> {
    let route = route::configured_transaction_route_on(parent).await?;
    transaction_by_route(key, &route, None).await
}
async fn transaction_by_route(
    key: Option<&WalletKey>,
    route: &NativeRoute,
    retained: Option<&TransactionRecordState>,
) -> Result<Option<Arc<Transaction>>, Error> {
    let Some(key) = key else {
        return Ok(None);
    };
    let mut query = transaction_query_on(&crate::models::TransactionQuery::default(), route)
        .filter(key_condition(&transaction_column("id", route), Some(key)));
    if let Some(state) = retained {
        if state.original_attribute("id") != Some(key_value(key)) {
            return Ok(None);
        }
        query = query
            .use_write_connection()
            .filter(original_uuid(route, state.original_attribute("uuid"))?);
    }
    let row = query
        .first::<TransactionRow>()
        .await
        .map_err(Error::from_framework_transport)?;
    let Some(row) = row else {
        return Ok(None);
    };
    let factories = laravel::resolve::<ConfiguredRecordFactories>()
        .await
        .map_err(Error::from_framework_transport)?;
    Ok(Some(hydrate_transaction(row, &factories, route)?))
}
pub(crate) async fn retained_transaction(
    transaction: &Transaction,
) -> Result<Arc<Transaction>, Error> {
    let state = transaction.record_state().expect("transaction state");
    let route = transaction_route(transaction)?;
    transaction_by_route(transaction.key().as_ref(), &route, Some(state))
        .await?
        .ok_or_else(|| {
            let model = route
                .metadata
                .model_identity
                .as_ref()
                .map(crate::records::ModelIdentity::rust_name)
                .unwrap_or(std::any::type_name::<crate::records::BaseTransactionRecord>());
            Error::infrastructure(laravel::model::ModelNotFound { model, key: None }.into())
        })
}

pub(crate) async fn refresh_from_transaction(
    transaction: &Transaction,
    fresh: &Transaction,
) -> Result<(), Error> {
    let state = transaction.record_state().expect("transaction state");
    state.replace_seed(fresh.record_state().expect("transaction state").snapshot());
    transaction.refresh_loaded_relations().await?;
    Ok(())
}
pub async fn reload_transaction(transaction: &Transaction) -> Result<(), Error> {
    let state = transaction.record_state().expect("transaction state");
    if !state.exists() {
        return Ok(());
    }
    let fresh = retained_transaction(transaction).await?;
    refresh_from_transaction(transaction, &fresh).await
}

/// Immutable comparison values for a single conditional confirmation write.
pub(crate) struct ConfirmationClaim {
    id: Option<WalletKey>,
    pub(crate) wallet: Option<WalletKey>,
    pub(crate) uuid: String,
    pub(crate) kind: crate::models::TransactionType,
    pub(crate) amount: String,
    pub(crate) confirmed: bool,
}
impl ConfirmationClaim {
    pub(crate) fn capture(transaction: &Transaction) -> Self {
        Self {
            id: transaction.key(),
            wallet: transaction.wallet_key(),
            uuid: transaction.uuid(),
            kind: transaction.transaction_type(),
            amount: transaction.amount(),
            confirmed: transaction.confirmed(),
        }
    }
}

pub async fn set_transaction_confirmation(
    transaction: &Transaction,
    confirmed: bool,
    updated: laravel::time::ZonedDateTime,
) -> Result<bool, Error> {
    claim_transaction_confirmation(
        transaction,
        &ConfirmationClaim::capture(transaction),
        confirmed,
        updated,
    )
    .await
}

pub(crate) async fn claim_transaction_confirmation(
    transaction: &Transaction,
    expected: &ConfirmationClaim,
    confirmed: bool,
    updated: laravel::time::ZonedDateTime,
) -> Result<bool, Error> {
    let route = transaction_route(transaction)?;
    let kind = match expected.kind {
        crate::models::TransactionType::Deposit => "deposit",
        crate::models::TransactionType::Withdraw => "withdraw",
    };
    let claim = route
        .ledger_write()
        .await?
        .filter(key_condition("id", expected.id.as_ref()))
        .filter(key_condition("wallet_id", expected.wallet.as_ref()))
        .filter(db::col("uuid").eq(uuid::text_on(
            expected.uuid.clone(),
            route.connection.driver(),
        )?))
        .filter(db::col("type").eq(kind))
        .filter(db::col("amount").eq(expected.amount.clone()))
        .filter(db::col("confirmed").eq(!confirmed))
        .filter(db::col("deleted_at").is_null());
    let rows = claim
        .update(values! {confirmed:confirmed,updated_at:updated.timestamp()})
        .await
        .map_err(Error::from_framework_transport)?;
    if rows > 0 {
        let state = transaction.record_state().expect("transaction state");
        state.set_attribute("confirmed", A::Bool(confirmed));
        state.set_attribute("updated_at", A::DateTime(updated));
        state.sync_original();
    }
    Ok(rows > 0)
}
async fn active_transaction_write(transaction: &Transaction) -> Result<db::Builder, Error> {
    let route = transaction_route(transaction)?;
    let state = transaction.record_state().expect("transaction state");
    Ok(route
        .ledger_write()
        .await?
        .filter(key_condition("id", transaction.key().as_ref()))
        .filter(original_uuid(&route, state.original_attribute("uuid"))?)
        .filter(db::col("deleted_at").is_null()))
}

pub async fn save_transaction(transaction: &Transaction) -> Result<bool, Error> {
    let state = transaction.record_state().expect("transaction state");
    let seed = state.snapshot();
    let now = laravel::now();
    let mut values = db::Values::new().set("updated_at", now.timestamp());
    for (column, value) in &seed.attributes {
        if column == "id" || column == "updated_at" {
            continue;
        }
        if seed
            .original
            .iter()
            .find(|(name, _)| name == column)
            .is_some_and(|(_, original)| transaction_attributes::equal(value, original))
        {
            continue;
        }
        values = values.set(
            column,
            transaction_attributes::binding_on(
                column,
                value.clone(),
                transaction_route(transaction)?.connection.driver(),
            )?,
        );
    }
    let rows = active_transaction_write(transaction)
        .await?
        .update(values)
        .await
        .map_err(Error::from_framework_transport)?;
    if rows > 0 {
        state.set_attribute("updated_at", A::DateTime(now));
        state.sync_original();
    }
    Ok(rows > 0)
}

#[derive(db::FromRow)]
struct BaseTransferRow {
    id: i64,
    from_id: i64,
    to_id: i64,
    deposit_id: i64,
    withdraw_id: i64,
    status: String,
    status_last: Option<String>,
    discount: String,
    fee: String,
    extra: Option<db::Json<crate::json::LiteralMetadata>>,
    uuid: String,
    created_at: Option<laravel::time::Timestamp>,
    updated_at: Option<laravel::time::Timestamp>,
    deleted_at: Option<laravel::time::Timestamp>,
}
struct TransferRow {
    base: BaseTransferRow,
    extras: Attributes,
}
impl db::FromRow for TransferRow {
    fn from_row(row: &db::AnyRow) -> laravel::Result<Self> {
        let base = <BaseTransferRow as db::FromRow>::from_row(row)?;
        const BASE: &[&str] = &[
            "id",
            "from_id",
            "to_id",
            "deposit_id",
            "withdraw_id",
            "status",
            "status_last",
            "discount",
            "fee",
            "extra",
            "uuid",
            "created_at",
            "updated_at",
            "deleted_at",
        ];
        let mut extras = vec![];
        for (index, column) in row.column_names().into_iter().enumerate() {
            if !BASE.contains(&column) {
                extras.push((
                    column.into(),
                    transaction_attributes::decode_extra(row, index)?,
                ));
            }
        }
        Ok(Self { base, extras })
    }
}
impl TransferRow {
    async fn model(self, route: &NativeRoute) -> Result<Arc<crate::models::Transfer>, Error> {
        let Self { base: row, extras } = self;
        if crate::transfer::TransferStatus::from_name(&row.status).is_none()
            || row
                .status_last
                .as_deref()
                .is_some_and(|name| crate::transfer::TransferStatus::from_name(name).is_none())
        {
            return Err(Error::runtime("Invalid persisted transfer status"));
        }
        let date = |date: Option<laravel::time::Timestamp>| {
            date.map(|v| A::DateTime(v.to_zoned_datetime(laravel::time::tz::TimeZone::UTC)))
                .unwrap_or(A::Null)
        };
        let mut attrs = vec![
            ("id".into(), A::Integer(row.id)),
            ("from_id".into(), A::Integer(row.from_id)),
            ("to_id".into(), A::Integer(row.to_id)),
            ("deposit_id".into(), A::Integer(row.deposit_id)),
            ("withdraw_id".into(), A::Integer(row.withdraw_id)),
            ("status".into(), A::Text(row.status)),
            (
                "status_last".into(),
                row.status_last.map(A::Text).unwrap_or(A::Null),
            ),
            ("discount".into(), A::Text(row.discount)),
            ("fee".into(), A::Text(row.fee)),
            (
                "extra".into(),
                row.extra.map(|value| A::Json(value.0.0)).unwrap_or(A::Null),
            ),
            ("uuid".into(), A::Text(row.uuid)),
            ("created_at".into(), date(row.created_at)),
            ("updated_at".into(), date(row.updated_at)),
            ("deleted_at".into(), date(row.deleted_at)),
        ];
        attrs.extend(extras);
        let seed = RecordSeed {
            table: Some(route.table.clone()),
            key: Some(WalletKey::Integer(row.id)),
            exists: true,
            original: attrs.clone(),
            attributes: attrs,
            connection: route.metadata.connection.clone(),
        };
        let factories = laravel::resolve::<ConfiguredRecordFactories>()
            .await
            .map_err(Error::from_framework_transport)?;
        Ok(Arc::new(crate::models::Transfer::from_record(
            factories.transfer_factory().make(Arc::new(
                crate::records::TransferRecordState::from_seed(seed),
            ))?,
        )))
    }
}
pub async fn transfer_by_id(
    key: Option<&WalletKey>,
) -> Result<Option<Arc<crate::models::Transfer>>, Error> {
    let route = configured_transfer_route().await?;
    match route
        .query()
        .filter(key_condition("id", key))
        .filter(db::col("deleted_at").is_null())
        .first::<TransferRow>()
        .await
        .map_err(Error::from_framework_transport)?
    {
        Some(row) => Ok(Some(row.model(&route).await?)),
        None => Ok(None),
    }
}
pub struct TransferRecordInput<'a> {
    pub from: &'a Wallet,
    pub to: &'a Wallet,
    pub withdraw: &'a Transaction,
    pub deposit: &'a Transaction,
    pub status: crate::transfer::TransferStatus,
    pub discount: i64,
    pub fee: &'a str,
    pub extra: Option<Metadata>,
    pub uuid: String,
    pub created_at: laravel::time::ZonedDateTime,
    pub updated_at: laravel::time::ZonedDateTime,
}

pub async fn create_transfer(
    input: TransferRecordInput<'_>,
) -> Result<Arc<crate::models::Transfer>, Error> {
    let TransferRecordInput {
        from,
        to,
        withdraw,
        deposit,
        status,
        discount,
        fee,
        extra,
        uuid,
        created_at: created,
        updated_at: updated,
    } = input;
    let dto = crate::transform::TransferDto {
        from_id: integer_key(from.key().as_ref())?,
        to_id: integer_key(to.key().as_ref())?,
        deposit_id: integer_key(deposit.key().as_ref())?,
        withdraw_id: integer_key(withdraw.key().as_ref())?,
        status,
        discount,
        fee: fee.into(),
        extra,
        uuid,
        created_at: created,
        updated_at: updated,
    };
    laravel::resolve::<dyn crate::transfer::TransferRepository>()
        .await
        .map_err(Error::from_framework_transport)?
        .insert_one(&dto)
        .await
}

pub async fn delete_transfer(transfer: &crate::models::Transfer) -> Result<bool, Error> {
    lifecycle::delete_transfer(transfer).await
}

mod transfer_query;
pub async fn transfer_count(query: &crate::models::TransferQuery) -> Result<u64, Error> {
    transfer_query::count(query).await
}
pub(crate) async fn transfer_query_get(
    query: &crate::models::TransferQuery,
) -> Result<Vec<Arc<crate::models::Transfer>>, Error> {
    transfer_query::get(query).await
}
pub(crate) async fn transfer_query_first(
    query: &crate::models::TransferQuery,
) -> Result<Option<Arc<crate::models::Transfer>>, Error> {
    transfer_query::first(query).await
}

fn transaction_column(column: &str, route: &NativeRoute) -> String {
    if let Some((table, field)) = column.split_once('.') {
        if [transaction_table(), wallet_table(), transfer_table()]
            .iter()
            .any(|name| name == table)
        {
            return format!(
                "{}.{}",
                physical(if table == transaction_table() {
                    &route.table
                } else {
                    table
                }),
                field
            );
        }
        column.to_owned()
    } else {
        format!("{}.{}", physical(&route.table), column)
    }
}
fn transaction_predicates(
    query: &crate::models::TransactionQuery,
    route: &NativeRoute,
) -> Vec<db::Condition> {
    use crate::models::TransactionFilter;
    let column = |name: &str| db::col(transaction_column(name, route));
    let mut predicates = Vec::new();
    if let Some(key) = &query.wallet_id {
        predicates.push(key_condition(
            &transaction_column("wallet_id", route),
            key.as_ref(),
        ));
    }
    if let Some((kind, key)) = &query.payable {
        predicates.push(column("payable_type").eq(kind.clone()));
        predicates.push(key_condition(
            &transaction_column("payable_id", route),
            key.as_ref(),
        ));
    }
    if let Some(kind) = query.kind {
        predicates.push(column("type").eq(match kind {
            crate::models::TransactionType::Deposit => "deposit",
            crate::models::TransactionType::Withdraw => "withdraw",
        }));
    }
    if let Some(confirmed) = query.confirmed {
        predicates.push(column("confirmed").eq(confirmed));
    }
    for (key, value) in &query.meta_text {
        predicates.push(column(&format!("meta->{key}")).eq(value.clone()));
    }
    for filter in &query.filters {
        predicates.push(match filter {
            TransactionFilter::MetaNull => column("meta").is_null(),
            TransactionFilter::MetaIn(key, values) => {
                column(&format!("meta->{key}")).is_in(values.clone())
            }
            TransactionFilter::CreatedBetween(start, end) => {
                column("created_at").between(start.timestamp(), end.timestamp())
            }
            TransactionFilter::PayableId(key) => {
                key_condition(&transaction_column("payable_id", route), Some(key))
            }
            TransactionFilter::PayableType(kind) => column("payable_type").eq(kind.clone()),
            TransactionFilter::Nested(nested) => db::all(transaction_predicates(nested, route)),
        });
    }
    predicates
}
fn transaction_query_on(
    query: &crate::models::TransactionQuery,
    route: &NativeRoute,
) -> db::Builder {
    let mut builder = route
        .query()
        .filter(db::col(transaction_column("deleted_at", route)).is_null())
        .filter(db::all(transaction_predicates(query, route)));
    for (table, left, right) in &query.joins {
        let table = if [wallet_table(), transaction_table(), transfer_table()].contains(table) {
            physical(table)
        } else {
            table.clone()
        };
        builder = builder.join(
            table,
            db::col(transaction_column(left, route)).eq(db::col(transaction_column(right, route))),
        );
    }
    if let Some(columns) = &query.columns {
        builder = builder.select(
            columns
                .iter()
                .map(|column| transaction_column(column, route))
                .collect::<Vec<_>>(),
        );
    }
    if query.latest {
        builder = builder
            .order_by(db::col(transaction_column("created_at", route)).desc())
            .order_by(db::col(transaction_column("id", route)).desc());
    }
    builder
}

async fn transaction_query(query: &crate::models::TransactionQuery) -> Result<db::Builder, Error> {
    Ok(transaction_query_on(
        query,
        &route::configured_transaction_route_on(query.parent_connection.as_deref()).await?,
    ))
}

pub async fn transaction_count(query: &crate::models::TransactionQuery) -> Result<u64, Error> {
    transaction_query(query)
        .await?
        .count()
        .await
        .map_err(Error::from_framework_transport)
}

#[derive(db::FromRow)]
struct BaseTransactionRow {
    id: i64,
    wallet_id: i64,
    payable_type: String,
    payable_id: i64,
    #[db(rename = "type")]
    kind: String,
    amount: String,
    confirmed: bool,
    meta: Option<db::Json<crate::json::LiteralMetadata>>,
    uuid: String,
    created_at: Option<laravel::time::Timestamp>,
    updated_at: Option<laravel::time::Timestamp>,
    deleted_at: Option<laravel::time::Timestamp>,
}
struct TransactionRow {
    base: BaseTransactionRow,
    extras: Attributes,
}
impl db::FromRow for TransactionRow {
    fn from_row(row: &db::AnyRow) -> laravel::Result<Self> {
        let base = <BaseTransactionRow as db::FromRow>::from_row(row)?;
        const BASE: &[&str] = &[
            "id",
            "wallet_id",
            "payable_type",
            "payable_id",
            "type",
            "amount",
            "confirmed",
            "meta",
            "uuid",
            "created_at",
            "updated_at",
            "deleted_at",
        ];
        let mut extras = vec![];
        for (index, column) in row.column_names().into_iter().enumerate() {
            if !BASE.contains(&column) {
                extras.push((
                    column.into(),
                    transaction_attributes::decode_extra(row, index)?,
                ));
            }
        }
        Ok(Self { base, extras })
    }
}

fn hydrate_transaction(
    row: TransactionRow,
    factories: &ConfiguredRecordFactories,
    route: &NativeRoute,
) -> Result<Arc<Transaction>, Error> {
    let TransactionRow { base: row, extras } = row;
    if !matches!(row.kind.as_str(), "deposit" | "withdraw") {
        return Err(Error::runtime("Invalid persisted transaction type"));
    }
    let date = |date: Option<laravel::time::Timestamp>| {
        date.map(|date| A::DateTime(date.to_zoned_datetime(laravel::time::tz::TimeZone::UTC)))
            .unwrap_or(A::Null)
    };
    let mut attrs = vec![
        ("id".into(), A::Integer(row.id)),
        ("wallet_id".into(), A::Integer(row.wallet_id)),
        ("payable_type".into(), A::Text(row.payable_type)),
        ("payable_id".into(), A::Integer(row.payable_id)),
        ("type".into(), A::Text(row.kind)),
        ("amount".into(), A::Text(row.amount)),
        ("confirmed".into(), A::Bool(row.confirmed)),
        (
            "meta".into(),
            row.meta.map(|value| A::Json(value.0.0)).unwrap_or(A::Null),
        ),
        ("uuid".into(), A::Text(row.uuid)),
        ("created_at".into(), date(row.created_at)),
        ("updated_at".into(), date(row.updated_at)),
        ("deleted_at".into(), date(row.deleted_at)),
    ];
    attrs.extend(extras);
    let seed = RecordSeed {
        connection: route.metadata.connection.clone(),
        table: Some(route.table.clone()),
        key: Some(WalletKey::Integer(row.id)),
        exists: true,
        original: attrs.clone(),
        attributes: attrs,
    };
    Ok(Arc::new(Transaction::from_record(
        factories
            .transaction_factory()
            .make(Arc::new(TransactionRecordState::from_seed(seed)))?,
    )))
}
pub async fn transactions(
    query: &crate::models::TransactionQuery,
) -> Result<Vec<Arc<Transaction>>, Error> {
    let route = route::configured_transaction_route_on(query.parent_connection.as_deref()).await?;
    let rows = transaction_query_on(query, &route)
        .get::<TransactionRow>()
        .await
        .map_err(Error::from_framework_transport)?;
    let factories = laravel::resolve::<ConfiguredRecordFactories>()
        .await
        .map_err(Error::from_framework_transport)?;
    let transactions = rows
        .into_iter()
        .map(|row| hydrate_transaction(row, &factories, &route))
        .collect::<Result<Vec<_>, _>>()?;
    if query.eager_wallet {
        load_transaction_wallets(&transactions).await?;
    }
    Ok(transactions)
}
pub async fn first_transaction(
    query: &crate::models::TransactionQuery,
) -> Result<Option<Arc<Transaction>>, Error> {
    let route = route::configured_transaction_route_on(query.parent_connection.as_deref()).await?;
    let row = transaction_query_on(query, &route)
        .first::<TransactionRow>()
        .await
        .map_err(Error::from_framework_transport)?;
    let Some(row) = row else {
        return Ok(None);
    };
    let factories = laravel::resolve::<ConfiguredRecordFactories>()
        .await
        .map_err(Error::from_framework_transport)?;
    let transaction = hydrate_transaction(row, &factories, &route)?;
    if query.eager_wallet {
        load_transaction_wallets(std::slice::from_ref(&transaction)).await?;
    }
    Ok(Some(transaction))
}
pub async fn paginate_transactions(
    query: &crate::models::TransactionQuery,
    per_page: u64,
    page: u64,
) -> Result<crate::models::TransactionPage, Error> {
    let route = route::configured_transaction_route_on(query.parent_connection.as_deref()).await?;
    let page = transaction_query_on(query, &route)
        .paginate::<TransactionRow>(per_page)
        .page(page)
        .await
        .map_err(Error::from_framework_transport)?;
    let more = page.has_more_pages();
    let factories = laravel::resolve::<ConfiguredRecordFactories>()
        .await
        .map_err(Error::from_framework_transport)?;
    let items = page
        .into_items()
        .into_iter()
        .map(|row| hydrate_transaction(row, &factories, &route))
        .collect::<Result<Vec<_>, _>>()?;
    if query.eager_wallet {
        load_transaction_wallets(&items).await?;
    }
    Ok(crate::models::TransactionPage { items, more })
}

pub async fn wallet_reload(wallet: &Wallet) -> Result<(), Error> {
    if !wallet.exists() {
        return Ok(());
    }
    let state = wallet
        .record_state()
        .expect("wallet always owns record state");
    let route = wallet_route(wallet)?;
    let row = route
        .query()
        .filter(key_condition("id", wallet.key().as_ref()))
        .filter(original_uuid(&route, state.original_attribute("uuid"))?)
        .first::<WalletRow>()
        .await
        .map_err(Error::from_framework_transport)?
        .ok_or_else(|| {
            Error::from_parts(
                crate::ErrorKind::ModelNotFound,
                "Wallet record was not found",
                "0",
                crate::ErrorOrigin::External,
                None,
            )
        })?;
    let mut seed = row.seed(&route);
    seed.table = Some(wallet.get_table());
    seed.connection = state.configured_connection();
    state.replace_seed(seed);
    laravel::resolve::<crate::bookkeeper::BookkeeperService>()
        .await
        .map_err(Error::from_framework_transport)?
        .forget(wallet)
        .await?;
    Ok(())
}

pub async fn transaction_update_confirmed(
    query: &crate::models::TransactionQuery,
    confirmed: bool,
) -> Result<u64, Error> {
    transaction_query(query)
        .await?
        .update(values! { confirmed: confirmed, updated_at: laravel::now().timestamp() })
        .await
        .map_err(Error::from_framework_transport)
}

pub async fn transaction_sum_amount(
    query: &crate::models::TransactionQuery,
) -> Result<crate::NumberInput, Error> {
    use laravel::stream::TryStreamExt;
    let mut amounts = transaction_query(query)
        .await?
        .select(["amount"])
        .cursor::<String>();
    let mut sum = crate::math::text_decimal::ExactSum::new();
    while let Some(amount) = amounts
        .try_next()
        .await
        .map_err(Error::from_framework_transport)?
    {
        sum.push(amount)?;
    }
    Ok(sum.finish()?.into())
}

pub async fn transaction_delete(query: &crate::models::TransactionQuery) -> Result<u64, Error> {
    let now = laravel::now().timestamp();
    transaction_query(query)
        .await?
        .update(values! { deleted_at: now, updated_at: now })
        .await
        .map_err(Error::from_framework_transport)
}

fn named_wallet_query(
    query: &crate::models::WalletRelationQuery,
    route: &NativeRoute,
) -> Result<db::Builder, Error> {
    let mut builder = route
        .query()
        .filter(db::col("holder_type").eq(query.holder_kind.clone()))
        .filter(key_condition("holder_id", query.holder_key.as_ref()))
        .filter(db::col("deleted_at").is_null());
    for uuid in &query.uuid {
        builder = builder
            .filter(db::col("uuid").eq(uuid::text_on(uuid.clone(), route.connection.driver())?));
    }
    for uuids in &query.uuids {
        builder = builder.filter(
            db::col("uuid").is_in(
                uuids
                    .iter()
                    .map(|value| uuid::text_on(value.clone(), route.connection.driver()))
                    .collect::<Result<Vec<_>, _>>()?,
            ),
        );
    }
    Ok(builder)
}
fn named_query_failure(actual: laravel::Error) -> Error {
    let mut error = Error::infrastructure(actual);
    error.kind = crate::ErrorKind::Query;
    error
}
pub(crate) fn named_wallet_missing() -> Error {
    let previous = Error::from_parts(
        crate::ErrorKind::ModelNotFound,
        "Wallet record was not found",
        "0",
        crate::ErrorOrigin::External,
        None,
    );
    Error::from_parts(
        crate::ErrorKind::ModelNotFound,
        previous.message(),
        "2048",
        crate::ErrorOrigin::Package,
        Some(previous.clone()),
    )
}
pub async fn named_wallets(
    query: &crate::models::WalletRelationQuery,
) -> Result<Vec<Arc<Wallet>>, Error> {
    let route = route::configured_wallet_route_on(query.parent_connection.as_deref()).await?;
    let rows = named_wallet_query(query, &route)?
        .get::<WalletRow>()
        .await
        .map_err(named_query_failure)?;
    let mut wallets = Vec::with_capacity(rows.len());
    for row in rows {
        wallets.push(wallet_from_seed(row.seed(&route)).await?);
    }
    Ok(wallets)
}
pub async fn named_wallet_count(query: &crate::models::WalletRelationQuery) -> Result<u64, Error> {
    let route = route::configured_wallet_route_on(query.parent_connection.as_deref()).await?;
    named_wallet_query(query, &route)?
        .count()
        .await
        .map_err(named_query_failure)
}
pub async fn first_named_wallet(
    query: &crate::models::WalletRelationQuery,
) -> Result<Option<Arc<Wallet>>, Error> {
    let route = route::configured_wallet_route_on(query.parent_connection.as_deref()).await?;
    match named_wallet_query(query, &route)?
        .first::<WalletRow>()
        .await
        .map_err(named_query_failure)?
    {
        Some(row) => Ok(Some(wallet_from_seed(row.seed(&route)).await?)),
        None => Ok(None),
    }
}
pub async fn wallet_by_uuid(uuid: &str) -> Result<Option<Arc<Wallet>>, Error> {
    let route = configured_wallet_route().await?;
    match route
        .query()
        .filter(db::col("uuid").eq(uuid::text_on(uuid, route.connection.driver())?))
        .filter(db::col("deleted_at").is_null())
        .first::<WalletRow>()
        .await
        .map_err(named_query_failure)?
    {
        Some(row) => Ok(Some(wallet_from_seed(row.seed(&route)).await?)),
        None => Ok(None),
    }
}
pub async fn create_named_wallet(seed: RecordSeed) -> Result<Arc<Wallet>, Error> {
    let wallet = wallet_from_seed(seed).await?;
    let state = wallet
        .record_state()
        .expect("wallet always owns record state");
    let seed = state.snapshot();
    let attrs = &seed.attributes;
    let holder_id = match wallet.holder_key() {
        Some(WalletKey::Integer(value)) => db::expr(value),
        Some(WalletKey::Text(value)) => db::expr(value),
        None => db::expr(None::<String>),
    };
    let description = attrs
        .iter()
        .find(|(name, _)| name == "description")
        .and_then(|(_, value)| {
            if let A::Text(value) = value {
                Some(value.clone())
            } else {
                None
            }
        });
    let now = laravel::now().timestamp();
    let route = wallet_route(&wallet)?;
    let id = route.query().insert_get_id(values! {
        holder_type: wallet.holder_type(), holder_id: holder_id,
        name: wallet.name(), slug: wallet.slug(), uuid: uuid::text_on(wallet.uuid(),route.connection.driver())?, description: description,
        meta: metadata(attrs, "meta"), balance: text(attrs, "balance"), decimal_places: wallet.decimal_places(),
        created_at: now, updated_at: now
    }, "id").await.map_err(named_query_failure)?;
    state.mark_persisted(WalletKey::Integer(id));
    Ok(wallet)
}
pub fn named_default_wallet_condition(
    holder_kind: &str,
    outer_key_column: &str,
    slug: &str,
) -> db::Condition {
    db::exists(
        db::table(physical(&wallet_table()))
            .filter(db::col("holder_type").eq(holder_kind))
            .filter(db::col("holder_id").eq(db::col(outer_key_column)))
            .filter(db::col("slug").eq(slug))
            .filter(db::col("deleted_at").is_null()),
    )
}

pub mod purchase;
pub(crate) use purchase::{record_purchase, record_purchases, update_purchase_status};

pub(crate) async fn update_transfer_status(
    status: crate::transfer::TransferStatus,
    ids: &[i64],
) -> Result<u64, Error> {
    if ids.is_empty() {
        return Ok(0);
    }
    configured_transfer_route()
        .await?
        .ledger_write()
        .await?
        .filter(db::col("id").is_in(ids.iter().copied()))
        .filter(db::col("deleted_at").is_null())
        .update(values! {status_last:db::col("status"),status:status.name()})
        .await
        .map_err(Error::from_framework_transport)
}

pub(crate) mod lifecycle;

mod transaction_attributes;

pub(crate) mod uuid;

mod repositories;
pub use repositories::{
    repository_find_transactions, repository_find_transfers, repository_insert_transaction,
    repository_insert_transactions, repository_insert_transfer, repository_insert_transfers,
};

mod refund;
pub(crate) use refund::lock_refund;

/// Include soft-deleted transfers so a retired key cannot be reused.
pub(crate) async fn operation_by_uuid(
    key: &str,
) -> Result<Option<Arc<crate::models::Transfer>>, Error> {
    let route = configured_transfer_route().await?;
    let row = route
        .ledger_write()
        .await?
        .filter(db::col("uuid").eq(uuid::text_on(key, route.connection.driver())?))
        .use_write_connection()
        .lock_for_update()
        .first::<TransferRow>()
        .await
        .map_err(Error::from_framework_transport)?;
    match row {
        Some(row) => Ok(Some(row.model(&route).await?)),
        None => Ok(None),
    }
}
