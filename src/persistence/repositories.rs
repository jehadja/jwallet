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

fn uuid_conditions(uuids: &[String], route: &NativeRoute) -> Result<db::Condition, Error> {
    let conditions = uuids
        .iter()
        .map(|id| Ok(db::col("uuid").eq(uuid::text_on(id.clone(), route.connection.driver())?)))
        .collect::<Result<Vec<_>, Error>>()?;
    Ok(db::any(conditions))
}
pub async fn repository_find_transactions(
    uuids: &[String],
) -> Result<Vec<Arc<Transaction>>, Error> {
    if uuids.is_empty() {
        return Ok(vec![]);
    }
    let route = configured_transaction_route().await?;
    let rows = route
        .query()
        .filter(uuid_conditions(uuids, &route)?)
        .filter(db::col("deleted_at").is_null())
        .get::<TransactionRow>()
        .await
        .map_err(Error::from_framework_transport)?;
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
    let rows = route
        .query()
        .filter(uuid_conditions(uuids, &route)?)
        .filter(db::col("deleted_at").is_null())
        .get::<TransferRow>()
        .await
        .map_err(Error::from_framework_transport)?;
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
    let mut rows = Vec::with_capacity(objects.len());
    for object in objects {
        rows.push(batch_values(
            transformer.extract(*object)?,
            &route,
            &*json,
            true,
        )?);
    }
    route
        .ledger_write()
        .await?
        .insert(rows)
        .await
        .map_err(Error::from_framework_transport)?;
    Ok(())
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
    let mut rows = Vec::with_capacity(objects.len());
    for object in objects {
        rows.push(batch_values(
            transformer.extract(*object)?,
            &route,
            &*json,
            false,
        )?);
    }
    route
        .ledger_write()
        .await?
        .insert(rows)
        .await
        .map_err(Error::from_framework_transport)?;
    Ok(())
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
