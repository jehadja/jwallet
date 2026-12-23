//! Parameterized updates of balances and configured wallet projections.
use crate::{
    Error, NumberInput,
    records::{AttributeValue as A, Attributes},
};
use laravel::db::{self, Raw, Values};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Default)]
pub struct WalletRepository;
impl WalletRepository {
    pub async fn update_balances(
        &self,
        values: Vec<(i64, NumberInput)>,
        columns_by_wallet: Vec<(i64, Attributes)>,
    ) -> Result<u64, Error> {
        self.update_matching(values, columns_by_wallet, None, None)
            .await
    }

    async fn update_matching(
        &self,
        values: Vec<(i64, NumberInput)>,
        columns_by_wallet: Vec<(i64, Attributes)>,
        participants: Option<&[WalletParticipant]>,
        previous: Option<&BTreeMap<i64, String>>,
    ) -> Result<u64, Error> {
        let balances: BTreeMap<_, _> = values.into_iter().collect();
        if balances.is_empty() {
            return Ok(0);
        }
        let mut projections: BTreeMap<i64, BTreeMap<String, A>> = BTreeMap::new();
        let mut columns = BTreeSet::new();
        columns.insert("balance".to_owned());
        for (id, attributes) in columns_by_wallet {
            if balances.contains_key(&id) {
                for (column, value) in attributes {
                    columns.insert(column.clone());
                    projections.entry(id).or_default().insert(column, value);
                }
            }
        }
        let route = crate::persistence::route_for_wallet_class().await?;
        let mut updates = Values::new().set("updated_at", laravel::now().timestamp());
        for column in columns {
            // Only constant SQL fragments enter the template. IDs and all values are bound;
            // Values::set validates and quotes the actual projection column separately.
            let mut expression = Raw::__template();
            expression.__sql("CASE");
            for (id, balance) in &balances {
                let projected = projections.get(id).and_then(|row| row.get(&column));
                let value = match projected {
                    Some(value) => value.clone(),
                    None if column == "balance" => match balance {
                        NumberInput::Integer(value) => A::Text(value.to_string()),
                        NumberInput::Text(value) => A::Text(value.clone()),
                        NumberInput::LegacyFloat(value) => {
                            A::Text(crate::math::legacy_float_text(*value))
                        }
                    },
                    None => A::Null,
                };
                expression.__sql(" WHEN id = ");
                expression.__value(*id);
                expression.__sql(" THEN ");
                let native = attribute_binding(&column, value)?;
                let cast_uuid =
                    column == "uuid" && route.connection.driver() == db::Driver::Postgres;
                if cast_uuid {
                    expression.__sql("CAST(");
                }
                expression.__value(native);
                if cast_uuid {
                    expression.__sql(" AS UUID)");
                }
            }
            expression.__sql(" END");
            updates = updates.set(column, expression);
        }
        let eligible = if let Some(participants) = participants {
            // A default relation may explicitly load a soft-deleted wallet. Match
            // only that participant, including its UUID, without restoring it or
            // broadening ordinary repository updates to include deleted rows.
            let mut conditions = Vec::with_capacity(balances.len());
            for (id, wallet) in participants {
                if !balances.contains_key(id) {
                    continue;
                }
                let actual = crate::persistence::wallet_route(wallet)?;
                if actual.connection.name() != route.connection.name()
                    || actual.table != route.table
                {
                    return Err(Error::connection_mismatch());
                }
                let uuid =
                    crate::persistence::uuid::text_on(wallet.uuid(), route.connection.driver())?;
                let deleted = db::col("deleted_at").is_null();
                let mut identity = vec![
                    db::col("id").eq(*id),
                    db::col("uuid").eq(uuid),
                    crate::persistence::original_holder(wallet)?,
                    if wallet.deleted_at().is_some() {
                        !deleted
                    } else {
                        deleted
                    },
                ];
                if let Some(previous) = previous {
                    let value = previous
                        .get(id)
                        .ok_or_else(|| Error::runtime("Missing wallet preimage"))?;
                    identity.push(db::col("balance").eq(value.clone()));
                }
                conditions.push(db::all(identity));
            }
            db::any(conditions)
        } else {
            db::all([
                db::col("id").is_in(balances.into_keys().collect::<Vec<_>>()),
                db::col("deleted_at").is_null(),
            ])
        };
        route
            .query()
            .filter(eligible)
            .update(updates)
            .await
            .map_err(query_error)
    }
}

pub(crate) fn query_error(actual: laravel::Error) -> Error {
    let mut error = Error::infrastructure(actual);
    error.kind = crate::ErrorKind::Query;
    error
}

pub(crate) fn attribute_binding(column: &str, value: A) -> Result<db::Value<'static>, Error> {
    if column == "meta" || column == "extra" {
        return match value {
            A::Null => Ok(db::Value::Json(None)),
            A::Text(text) => crate::json::decode_metadata(&text)
                .map(db::Value::json)
                .map_err(|mut error| {
                    error.kind = crate::ErrorKind::Query;
                    error
                }),
            A::Json(value) => Ok(db::Value::json(value)),
            other => Ok(db::Value::json(match other {
                A::Bool(value) => serde_json::json!(value),
                A::Integer(value) => serde_json::json!(value),
                A::LegacyFloat(value) => serde_json::json!(value),
                A::DateTime(value) => serde_json::json!(value.to_string()),
                _ => unreachable!("null/text/JSON handled above"),
            })),
        };
    }
    Ok(match value {
        A::Null if matches!(column, "created_at" | "updated_at" | "deleted_at") => {
            db::Value::Timestamp(None)
        }
        A::Null => db::Value::Text(None),
        A::Bool(value) if column == "balance" => {
            db::Value::Text(Some(if value { "1" } else { "" }.into()))
        }
        A::Integer(value) if column == "balance" => db::Value::Text(Some(value.to_string().into())),
        A::LegacyFloat(value) if column == "balance" => {
            db::Value::Text(Some(crate::math::legacy_float_text(value).into()))
        }
        A::Bool(value) => db::Value::Boolean(Some(value)),
        A::Integer(value) => db::Value::BigInteger(Some(value)),
        A::LegacyFloat(value) => db::Value::Double(Some(value)),
        A::Text(value) => db::Value::Text(Some(value.into())),
        A::Json(value) => db::Value::json(value),
        A::DateTime(value) => db::Value::Timestamp(Some(value.timestamp())),
    })
}

pub(crate) fn attribute_expression_on(
    column: &str,
    value: A,
    driver: db::Driver,
) -> Result<db::Expr, Error> {
    let value = attribute_binding(column, value)?;
    Ok(if column == "uuid" {
        crate::persistence::uuid::expression_on(value, driver)
    } else {
        db::expr(value)
    })
}

pub type WalletParticipant = (i64, std::sync::Arc<crate::models::Wallet>);

#[async_trait::async_trait]
pub trait WalletBalanceRepository: Send + Sync {
    /// Custom writers retain their participant hook and are responsible for
    /// guarding the supplied preimages on the enlisted financial connection.
    async fn update_checked(
        &self,
        participants: &[WalletParticipant],
        _previous: &BTreeMap<i64, String>,
        values: Vec<(i64, NumberInput)>,
        columns: Vec<(i64, Attributes)>,
    ) -> Result<u64, Error> {
        self.update_participants(participants, values, columns)
            .await
    }

    /// Project the exact participants enlisted in the current SQL transaction.
    /// The number of rows reported must equal the number of balances supplied.
    async fn update_participants(
        &self,
        _participants: &[WalletParticipant],
        values: Vec<(i64, NumberInput)>,
        columns_by_wallet: Vec<(i64, Attributes)>,
    ) -> Result<u64, Error> {
        self.update_balances(values, columns_by_wallet).await
    }

    async fn update_balances(
        &self,
        values: Vec<(i64, NumberInput)>,
        columns_by_wallet: Vec<(i64, Attributes)>,
    ) -> Result<u64, Error>;
}
#[async_trait::async_trait]
impl WalletBalanceRepository for WalletRepository {
    async fn update_checked(
        &self,
        participants: &[WalletParticipant],
        previous: &BTreeMap<i64, String>,
        values: Vec<(i64, NumberInput)>,
        columns: Vec<(i64, Attributes)>,
    ) -> Result<u64, Error> {
        self.update_matching(values, columns, Some(participants), Some(previous))
            .await
    }

    async fn update_participants(
        &self,
        participants: &[WalletParticipant],
        values: Vec<(i64, NumberInput)>,
        columns_by_wallet: Vec<(i64, Attributes)>,
    ) -> Result<u64, Error> {
        self.update_matching(values, columns_by_wallet, Some(participants), None)
            .await
    }

    async fn update_balances(
        &self,
        values: Vec<(i64, NumberInput)>,
        columns_by_wallet: Vec<(i64, Attributes)>,
    ) -> Result<u64, Error> {
        WalletRepository::update_balances(self, values, columns_by_wallet).await
    }
}

/// Replaceable wallet creation, lookups and basket eager loading.
///
/// Default model relations retain their separate lazy, soft-deleted lookup policy.
#[async_trait::async_trait]
pub trait WalletModelRepository: Send + Sync {
    async fn create(
        &self,
        attributes: Attributes,
    ) -> Result<std::sync::Arc<crate::models::Wallet>, Error> {
        crate::persistence::create_named_wallet(crate::records::RecordSeed {
            table: Some(crate::persistence::wallet_table()),
            attributes,
            ..crate::records::RecordSeed::empty()
        })
        .await
    }
    async fn find_by_id(
        &self,
        id: i64,
    ) -> Result<Option<std::sync::Arc<crate::models::Wallet>>, Error> {
        optional_wallet(self.get_by_id(id).await)
    }
    async fn find_by_uuid(
        &self,
        uuid: &str,
    ) -> Result<Option<std::sync::Arc<crate::models::Wallet>>, Error> {
        optional_wallet(self.get_by_uuid(uuid).await)
    }
    async fn find_by_slug(
        &self,
        holder_type: &str,
        holder_id: Option<&crate::state::WalletKey>,
        slug: &str,
    ) -> Result<Option<std::sync::Arc<crate::models::Wallet>>, Error> {
        optional_wallet(self.get_by_slug(holder_type, holder_id, slug).await)
    }
    async fn get_by_id(&self, id: i64) -> Result<std::sync::Arc<crate::models::Wallet>, Error> {
        crate::persistence::get_wallet_by_id(id).await
    }
    async fn get_by_uuid(
        &self,
        uuid: &str,
    ) -> Result<std::sync::Arc<crate::models::Wallet>, Error> {
        crate::persistence::get_wallet_by_uuid(uuid).await
    }
    async fn get_by_slug(
        &self,
        holder_type: &str,
        holder_id: Option<&crate::state::WalletKey>,
        slug: &str,
    ) -> Result<std::sync::Arc<crate::models::Wallet>, Error> {
        crate::persistence::get_wallet_by_slug(holder_type, holder_id, slug).await
    }
    async fn find_default_all(
        &self,
        holder_type: &str,
        holder_ids: &[crate::state::WalletKey],
    ) -> Result<Vec<std::sync::Arc<crate::models::Wallet>>, Error> {
        crate::persistence::find_default_wallets(holder_type, holder_ids).await
    }
}
#[async_trait::async_trait]
impl WalletModelRepository for WalletRepository {}

fn optional_wallet(
    result: Result<std::sync::Arc<crate::models::Wallet>, Error>,
) -> Result<Option<std::sync::Arc<crate::models::Wallet>>, Error> {
    match result {
        Ok(wallet) => Ok(Some(wallet)),
        Err(error)
            if error.kind() == crate::ErrorKind::ModelNotFound
                && error.origin() == crate::ErrorOrigin::Package =>
        {
            Ok(None)
        }
        Err(error) => Err(error),
    }
}

/// Replaceable transaction persistence, preserving one-model and bulk call phases.
#[async_trait::async_trait]
pub trait TransactionRepository: Send + Sync {
    async fn insert_one(
        &self,
        dto: &dyn crate::transform::TransactionDtoContract,
    ) -> Result<std::sync::Arc<crate::models::Transaction>, Error> {
        crate::persistence::repository_insert_transaction(dto).await
    }
    async fn insert(
        &self,
        objects: &[&dyn crate::transform::TransactionDtoContract],
    ) -> Result<(), Error> {
        crate::persistence::repository_insert_transactions(objects).await
    }

    async fn find_by_uuids(
        &self,
        uuids: &[String],
    ) -> Result<Vec<std::sync::Arc<crate::models::Transaction>>, Error> {
        crate::persistence::repository_find_transactions(uuids).await
    }
}
#[derive(Default)]
pub struct SqlTransactionRepository;
#[async_trait::async_trait]
impl TransactionRepository for SqlTransactionRepository {}
