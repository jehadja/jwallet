//! Operational repository adapters over the current real SQL paths.
use super::*;
use crate::transform::{TransactionDto, TransactionDtoContract, TransferDtoContract};

pub async fn repository_insert_transaction(
    dto: &dyn TransactionDtoContract,
) -> Result<Arc<Transaction>, Error> {
    create_transaction(TransactionDto {
        uuid: dto.uuid().into(),
        payable_type: dto.payable_type().into(),
        payable_id: dto.payable_id().clone(),
        wallet_id: dto.wallet_id(),
        transaction_type: dto.transaction_type(),
        amount: dto.amount().clone(),
        confirmed: dto.confirmed(),
        meta: dto.meta().cloned(),
        created_at: dto.created_at().clone(),
        updated_at: dto.updated_at().clone(),
    })
    .await
}

pub async fn repository_insert_transfer(
    dto: &dyn TransferDtoContract,
) -> Result<Arc<crate::models::Transfer>, Error> {
    let transformer = laravel::resolve::<dyn crate::transform::TransferDtoTransformer>()
        .await
        .map_err(Error::from_framework_transport)?;
    let attrs = transformer.extract(dto)?;
    let factories = laravel::resolve::<ConfiguredRecordFactories>()
        .await
        .map_err(Error::from_framework_transport)?;
    let factory = factories.transfer_factory();
    let mut seed = RecordSeed {
        connection: None,
        table: Some(transfer_table()),
        key: None,
        exists: false,
        attributes: attrs,
        original: vec![],
    };
    route::apply_metadata(&mut seed, factory.route());
    let transfer = Arc::new(crate::models::Transfer::from_record(factory.make(
        Arc::new(crate::records::TransferRecordState::from_seed(seed)),
    )?));
    let route = transfer_route(&transfer)?;
    let state = transfer.record_state().expect("transfer state");
    let mut values = db::Values::new();
    for (column, value) in state.snapshot().attributes {
        values = values.set(
            &column,
            crate::repository::attribute_expression_on(&column, value, route.connection.driver())?,
        );
    }
    let id = route
        .ledger_write()
        .await?
        .insert_get_id(values, "id")
        .await
        .map_err(Error::from_framework_transport)?;
    state.mark_persisted(WalletKey::Integer(id));
    Ok(transfer)
}

// Bound both statement size and parameter count, including columns added by
// custom transformers. Each extracted attribute contributes at most one bind.
pub(super) const BIND_BUDGET: usize = 4096;

async fn find_rows<T: db::FromRow + Send + 'static>(
    uuids: &[String],
    route: &NativeRoute,
    key: impl Fn(&T) -> &str,
) -> Result<Vec<T>, Error> {
    let mut rows = Vec::with_capacity(uuids.len());
    for chunk in uuids.chunks(BIND_BUDGET) {
        let values = chunk
            .iter()
            .map(|uuid| uuid::text_on(uuid.clone(), route.connection.driver()))
            .collect::<Result<Vec<_>, _>>()?;
        rows.extend(
            route
                .query()
                .filter(db::col("uuid").is_in(values))
                .filter(db::col("deleted_at").is_null())
                // The pinned UUID lookup emits the lower leg UUID first,
                // even when its row was inserted second. Event order is observable.
                .order_by(db::col("uuid").asc())
                .get::<T>()
                .await
                .map_err(Error::from_framework_transport)?,
        );
    }
    if uuids.len() > BIND_BUDGET {
        // A repeated UUID spanning two chunks still denotes one database row.
        rows.sort_unstable_by(|left, right| key(left).cmp(key(right)));
        rows.dedup_by(|left, right| key(left) == key(right));
    }
    Ok(rows)
}

pub async fn repository_find_transactions(
    uuids: &[String],
) -> Result<Vec<Arc<Transaction>>, Error> {
    if uuids.is_empty() {
        return Ok(vec![]);
    }
    let route = configured_transaction_route().await?;
    let rows = find_rows(uuids, &route, |row: &TransactionRow| &row.base.uuid).await?;
    let factories = laravel::resolve::<ConfiguredRecordFactories>()
        .await
        .map_err(Error::from_framework_transport)?;
    rows.into_iter()
        .map(|row| hydrate_transaction(row, &factories, &route))
        .collect()
}
pub async fn repository_find_transfers(
    uuids: &[String],
) -> Result<Vec<Arc<crate::models::Transfer>>, Error> {
    if uuids.is_empty() {
        return Ok(vec![]);
    }
    let route = configured_transfer_route().await?;
    let rows = find_rows(uuids, &route, |row: &TransferRow| &row.base.uuid).await?;
    let mut results = Vec::with_capacity(rows.len());
    for row in rows {
        results.push(row.model(&route).await?);
    }
    Ok(results)
}

/// Bulk insert uses prototype routing and never constructs a phantom model.
pub async fn repository_insert_transactions(
    objects: &[&dyn TransactionDtoContract],
) -> Result<(), Error> {
    if objects.is_empty() {
        return Ok(());
    }
    let route = configured_transaction_route().await?;
    let transformer = laravel::resolve::<dyn crate::transform::TransactionDtoTransformer>()
        .await
        .map_err(Error::from_framework_transport)?;
    let json = laravel::resolve::<dyn crate::json::JsonOperations>()
        .await
        .map_err(Error::from_framework_transport)?;
    insert_rows(
        &route,
        objects.iter().map(|object| transformer.extract(*object)),
        &*json,
        true,
    )
    .await
}
pub async fn repository_insert_transfers(
    objects: &[&dyn TransferDtoContract],
) -> Result<(), Error> {
    if objects.is_empty() {
        return Ok(());
    }
    let route = configured_transfer_route().await?;
    let transformer = laravel::resolve::<dyn crate::transform::TransferDtoTransformer>()
        .await
        .map_err(Error::from_framework_transport)?;
    let json = laravel::resolve::<dyn crate::json::JsonOperations>()
        .await
        .map_err(Error::from_framework_transport)?;
    insert_rows(
        &route,
        objects.iter().map(|object| transformer.extract(*object)),
        &*json,
        false,
    )
    .await
}

async fn insert_rows(
    route: &NativeRoute,
    objects: impl Iterator<Item = Result<Attributes, Error>>,
    json: &dyn crate::json::JsonOperations,
    transaction: bool,
) -> Result<(), Error> {
    let mut rows = Vec::with_capacity(objects.size_hint().0);
    let mut columns: Vec<String> = Vec::new();
    let mut uniform = true;
    for object in objects {
        let attrs = object?;
        if rows.is_empty() {
            columns.extend(attrs.iter().map(|(name, _)| name.clone()));
        } else if uniform && columns.iter().ne(attrs.iter().map(|(name, _)| name)) {
            // The SDK matches columns by name, so a transformer may reorder
            // them. Leave invalid shapes to the native whole-batch validator
            // to preserve its error and original row number across chunks.
            uniform = attrs.len() == columns.len()
                && columns
                    .iter()
                    .all(|key| attrs.iter().any(|(other, _)| key == other));
        }
        rows.push(batch_values(attrs, route, json, transaction)?);
    }
    let query = route.ledger_write().await?;
    let chunk_size = (BIND_BUDGET / columns.len().max(1)).max(1);
    if !uniform || rows.len() <= chunk_size {
        query
            .insert(rows)
            .await
            .map_err(Error::from_framework_transport)?;
        return Ok(());
    }
    // Public repositories can be used directly. A transaction (or nested
    // savepoint) keeps earlier chunks invisible if a later statement fails.
    route
        .connection
        .transaction(async |_| {
            let mut rows = rows.into_iter();
            while !rows.as_slice().is_empty() {
                query
                    .insert(rows.by_ref().take(chunk_size).collect::<Vec<_>>())
                    .await?;
            }
            Ok(())
        })
        .await
        .map_err(Error::from_framework_transport)
}

fn batch_values(
    attrs: Attributes,
    route: &NativeRoute,
    json: &dyn crate::json::JsonOperations,
    transaction: bool,
) -> Result<db::Values, Error> {
    let mut values = db::Values::new();
    for (column, value) in attrs {
        let value = if transaction && column == "amount" {
            transaction_attributes::canonical_amount(value)?
        } else {
            value
        };
        let expression = match value {
            A::Json(value) if value.is_array() || value.is_object() => {
                let encoded = json.encode(&crate::json::JsonGraph::from_metadata(value))?;
                if route.connection.driver() == db::Driver::Postgres {
                    let mut sql = db::Raw::__template();
                    sql.__sql("CAST(");
                    sql.__value(db::Value::Text(encoded.map(Into::into)));
                    sql.__sql(" AS JSON)");
                    db::expr(sql)
                } else {
                    // Bind the encoder result itself. Parsing and re-encoding here
                    // would bypass the configurable writer's observable output.
                    db::expr(db::Value::Text(encoded.map(Into::into)))
                }
            }
            value if transaction => {
                transaction_attributes::binding_on(&column, value, route.connection.driver())?
            }
            value => crate::repository::attribute_expression_on(
                &column,
                value,
                route.connection.driver(),
            )?,
        };
        values = values.set(&column, expression);
    }
    Ok(values)
}
