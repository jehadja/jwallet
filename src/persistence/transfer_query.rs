//! Transfer-history reads using configured record routes and actual row hydration.
use super::*;

fn scoped_builder(query: &crate::models::TransferQuery, route: &NativeRoute) -> db::Builder {
    let mut builder = route.query().filter(db::col("deleted_at").is_null());
    if let Some(key) = &query.to_id {
        builder = builder.filter(key_condition("to_id", key.as_ref()));
    }
    if let Some(ids) = &query.from_ids {
        builder = builder.filter(db::any(
            ids.iter()
                .map(|key| key_condition("from_id", key.as_ref()))
                .collect::<Vec<_>>(),
        ));
    }
    if let Some(status) = query.status {
        builder = builder.filter(db::col("status").eq(status.name()));
    }
    builder
}

pub(super) async fn count(query: &crate::models::TransferQuery) -> Result<u64, Error> {
    let route = route::configured_transfer_route_on(query.parent_connection.as_deref()).await?;
    scoped_builder(query, &route)
        .count()
        .await
        .map_err(Error::from_framework_transport)
}

pub(super) async fn get(
    query: &crate::models::TransferQuery,
) -> Result<Vec<Arc<crate::models::Transfer>>, Error> {
    let route = route::configured_transfer_route_on(query.parent_connection.as_deref()).await?;
    let rows = scoped_builder(query, &route)
        .get::<TransferRow>()
        .await
        .map_err(Error::from_framework_transport)?;
    let mut models = Vec::with_capacity(rows.len());
    for row in rows {
        models.push(row.model(&route).await?);
    }
    Ok(models)
}

pub(super) async fn first(
    query: &crate::models::TransferQuery,
) -> Result<Option<Arc<crate::models::Transfer>>, Error> {
    let route = route::configured_transfer_route_on(query.parent_connection.as_deref()).await?;
    match scoped_builder(query, &route)
        .first::<TransferRow>()
        .await
        .map_err(Error::from_framework_transport)?
    {
        Some(row) => Ok(Some(row.model(&route).await?)),
        None => Ok(None),
    }
}
