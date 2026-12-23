//! Native configured wallet query boundary.
use super::{Wallet, WalletQueryPort, WalletQueryProvider};
use std::sync::Arc;

#[derive(Clone)]
struct WalletQuery {
    table: String,
    connection: Option<String>,
    keys: Vec<Option<crate::state::WalletKey>>,
}
impl Wallet {
    pub fn query() -> Arc<dyn WalletQueryPort> {
        Self::default().new_query()
    }
}
impl WalletQueryProvider for Wallet {
    fn new_query(&self) -> Arc<dyn WalletQueryPort> {
        Arc::new(WalletQuery {
            table: self.get_table(),
            connection: self._record.state().configured_connection(),
            keys: vec![],
        })
    }
}
#[async_trait::async_trait]
impl WalletQueryPort for WalletQuery {
    fn where_key(
        self: Arc<Self>,
        key: Option<crate::state::WalletKey>,
    ) -> Arc<dyn WalletQueryPort> {
        let mut query = (*self).clone();
        query.keys.push(key);
        Arc::new(query)
    }
    async fn update(&self, values: crate::Metadata) -> Result<u64, crate::Error> {
        use crate::records::AttributeValue as A;
        use laravel::db;
        let object = values
            .as_object()
            .ok_or_else(|| crate::Error::runtime("Wallet updates require named attributes"))?;
        if object.is_empty() {
            return Ok(0);
        }
        let connection = match &self.connection {
            Some(name) => db::connection(name),
            None => db::default_connection(),
        }
        .map_err(crate::repository::query_error)?;
        let mut updates = db::Values::new().set("updated_at", laravel::now().timestamp());
        for (column, value) in object {
            let value = match value {
                serde_json::Value::Null => A::Null,
                serde_json::Value::Bool(value) => A::Bool(*value),
                serde_json::Value::String(value) => A::Text(value.clone()),
                serde_json::Value::Number(value) if value.is_i64() => {
                    A::Integer(value.as_i64().expect("checked integer"))
                }
                value => A::Json(value.clone()),
            };
            updates = updates.set(
                column,
                crate::repository::attribute_expression_on(column, value, connection.driver())?,
            );
        }
        let mut query = connection
            .table(crate::persistence::physical(&self.table))
            .filter(db::col("deleted_at").is_null());
        for key in &self.keys {
            query = query.filter(match key {
                Some(crate::state::WalletKey::Integer(key)) => db::col("id").eq(*key),
                Some(crate::state::WalletKey::Text(key)) => db::col("id").eq(key.clone()),
                None => db::col("id").is_null(),
            });
        }
        query
            .update(updates)
            .await
            .map_err(crate::repository::query_error)
    }
}
