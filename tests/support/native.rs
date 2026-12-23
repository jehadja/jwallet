//! Read native framework observations without implementing wallet state.

pub async fn native_transaction_is_active() -> laravel::Result<bool> {
    use std::sync::{Arc, Mutex};
    const OBSERVATION_SQL: &str = "SELECT 1 AS jwallet_native_transaction_observation";
    let observed = Arc::new(Mutex::new(None));
    let capture = Arc::clone(&observed);
    laravel::db::listen(move |query| {
        if query.sql == OBSERVATION_SQL {
            *capture.lock().expect("native observer lock") = Some(query.joined_transaction);
        }
    });
    laravel::db::query!("SELECT 1 AS jwallet_native_transaction_observation")
        .select()
        .await?;
    let value = observed
        .lock()
        .expect("native observer lock")
        .take()
        .expect("native listener must observe the actual query");
    Ok(value)
}

#[cfg(test)]
mod support_checks {
    use super::*;

    #[laravel::test(app = crate::support::create_app)]
    async fn native_observer_reports_actual_outside_inside_outside(_app: laravel::Application) {
        assert!(!native_transaction_is_active().await.unwrap());
        laravel::db::transaction(async |_tx| {
            assert!(native_transaction_is_active().await?);
            Ok::<_, laravel::Error>(())
        })
        .await
        .unwrap();
        assert!(!native_transaction_is_active().await.unwrap());
    }
}

#[laravel::test(app=crate::support::create_app)]
async fn native_sqlite_profile_matches_reference_foreign_key_setting(_app: laravel::Application) {
    let driver = laravel::db::default_connection().unwrap().driver();
    if driver != laravel::db::Driver::Sqlite {
        let version = laravel::db::query!("SELECT version()")
            .scalar::<String>()
            .await
            .unwrap()
            .expect("actual backend version");
        assert!(!version.is_empty());
        println!(
            "native_backend_profile={}",
            serde_json::json!({"driver":driver.to_string(),"version":version,"pool_max_connections":1})
        );
        return;
    }
    let version = laravel::db::query!("SELECT sqlite_version()")
        .scalar::<String>()
        .await
        .unwrap()
        .expect("actual SQLite version row");
    let foreign_keys = laravel::db::query!("PRAGMA foreign_keys")
        .scalar::<i64>()
        .await
        .unwrap()
        .expect("actual foreign_keys PRAGMA row");
    println!(
        "native_sqlite_profile={}",
        serde_json::json!({"version":version,"foreign_keys":foreign_keys,"database_url":"sqlite::memory:","pool_max_connections":1})
    );
    assert_eq!(
        foreign_keys, 0,
        "Match isolated PHP oracle profile, not a global production setting"
    );
}

/// Read the actual configured logical purchase table through the source test prefix.
/// This performs no schema creation and does not call a package existence service.
pub async fn purchase_transfer_exists(
    logical_table: &str,
    key: Option<&jwallet::state::WalletKey>,
) -> laravel::Result<bool> {
    // Explicit source test connection prefix. No production naming policy is supplied here.
    let query = laravel::db::table(format!("tests{logical_table}"));
    let column = laravel::db::col("transfer_id");
    let query = match key {
        None => query.filter(column.is_null()),
        Some(jwallet::state::WalletKey::Integer(value)) => query.filter(column.eq(*value)),
        Some(jwallet::state::WalletKey::Text(value)) => query.filter(match value.parse::<i64>() {
            Ok(value) => column.eq(value),
            Err(_) => column.eq(value.clone()),
        }),
    };
    Ok(query.count().await? > 0)
}

#[cfg(test)]
mod purchase_query_checks {
    use super::*;
    use jwallet::state::WalletKey;
    #[laravel::test(app=crate::support::create_app)]
    async fn source_purchase_query_reads_requested_physical_table_and_propagates_failures(
        _app: laravel::Application,
    ) {
        laravel::db::default_connection()
            .unwrap()
            .schema()
            .create("testspurchase_probe", |table| {
                table.id();
                table.big_integer("transfer_id").nullable();
            })
            .await
            .unwrap();
        laravel::db::default_connection()
            .unwrap()
            .schema()
            .create("testspurchase_custom", |table| {
                table.id();
                table.big_integer("transfer_id").nullable();
            })
            .await
            .unwrap();
        laravel::db::query!("INSERT INTO testspurchase_probe(id,transfer_id) VALUES(1,123)")
            .statement()
            .await
            .unwrap();
        laravel::db::query!("INSERT INTO testspurchase_custom(id,transfer_id) VALUES(1,456)")
            .statement()
            .await
            .unwrap();
        assert!(
            purchase_transfer_exists("purchase_probe", Some(&WalletKey::Integer(123)))
                .await
                .unwrap()
        );
        assert!(
            !purchase_transfer_exists("purchase_custom", Some(&WalletKey::Integer(123)))
                .await
                .unwrap()
        );
        assert!(
            purchase_transfer_exists("purchase_custom", Some(&WalletKey::Text("456".into())))
                .await
                .unwrap()
        );
        assert!(
            !purchase_transfer_exists("purchase_probe", None)
                .await
                .unwrap()
        );
        laravel::db::query!("INSERT INTO testspurchase_probe(id,transfer_id) VALUES(2,NULL)")
            .statement()
            .await
            .unwrap();
        assert!(
            purchase_transfer_exists("purchase_probe", None)
                .await
                .unwrap()
        );
        laravel::db::query!("DROP TABLE testspurchase_custom")
            .statement()
            .await
            .unwrap();
        assert!(
            purchase_transfer_exists("purchase_custom", Some(&WalletKey::Integer(456)))
                .await
                .is_err()
        );
    }
}

/// Raw SQL wallet balance cell; no model cast or computed wallet balance accessor.
pub async fn wallet_balance_value(
    logical_table: &str,
    key: Option<&jwallet::state::WalletKey>,
) -> laravel::Result<Option<jwallet::records::AttributeValue>> {
    let driver = laravel::db::default_connection()?.driver();
    let query = laravel::db::table(format!("tests{logical_table}"));
    let column = laravel::db::col("id");
    let query = match key {
        None => query.filter(column.is_null()),
        Some(jwallet::state::WalletKey::Integer(value)) => query.filter(column.eq(*value)),
        Some(jwallet::state::WalletKey::Text(value)) => query.filter(match value.parse::<i64>() {
            Ok(value) => column.eq(value),
            Err(_) => column.eq(value.clone()),
        }),
    };
    if driver != laravel::db::Driver::Sqlite {
        return Ok(query
            .select(["balance"])
            .first::<Option<String>>()
            .await?
            .map(|value| {
                value
                    .map(jwallet::records::AttributeValue::Text)
                    .unwrap_or(jwallet::records::AttributeValue::Null)
            }));
    }
    Ok(query
        .select((
            "balance",
            laravel::db::raw!("typeof(balance)").alias("jwallet_kind"),
        ))
        .first::<RawBalanceCell>()
        .await?
        .map(|cell| cell.0))
}
struct RawBalanceCell(jwallet::records::AttributeValue);
impl laravel::db::FromRow for RawBalanceCell {
    fn from_row(row: &laravel::db::AnyRow) -> laravel::Result<Self> {
        use jwallet::records::AttributeValue;
        let kind: String = row.try_get("jwallet_kind")?;
        let value = match kind.as_str() {
            "null" => AttributeValue::Null,
            "integer" => AttributeValue::Integer(row.try_get("balance")?),
            "real" => AttributeValue::LegacyFloat(row.try_get("balance")?),
            "text" => AttributeValue::Text(row.try_get("balance")?),
            _ => {
                return Err(laravel::Error::msg(
                    "unsupported raw SQLite balance cell type",
                ));
            }
        };
        Ok(Self(value))
    }
}

#[cfg(test)]
mod deletion_checks {
    use super::*;
    use jwallet::state::WalletKey;
    #[laravel::test(app=crate::support::create_app)]
    async fn native_purchase_delete_matches_only_actual_key_and_propagates_missing_table(
        _app: laravel::Application,
    ) {
        laravel::db::default_connection()
            .unwrap()
            .schema()
            .create("testspurchase_delete", |table| {
                table.id();
                table.big_integer("transfer_id").nullable();
            })
            .await
            .unwrap();
        laravel::db::query!(
            "INSERT INTO testspurchase_delete(id,transfer_id) VALUES(1,34),(2,NULL),(3,99)"
        )
        .statement()
        .await
        .unwrap();
        assert_eq!(
            delete_purchase_transfer("purchase_delete", None)
                .await
                .unwrap(),
            1
        );
        assert_eq!(
            delete_purchase_transfer("purchase_delete", Some(&WalletKey::Text("34".into())))
                .await
                .unwrap(),
            1
        );
        assert_eq!(
            laravel::db::table("testspurchase_delete")
                .count()
                .await
                .unwrap(),
            1
        );
        assert_eq!(
            delete_purchase_transfer("purchase_delete", Some(&WalletKey::Integer(34)))
                .await
                .unwrap(),
            0
        );
        assert!(
            delete_purchase_transfer("missing_purchase_table", Some(&WalletKey::Integer(99)))
                .await
                .is_err()
        );
    }
}
#[cfg(test)]
mod balance_value_checks {
    use super::*;
    use jwallet::{records::AttributeValue, state::WalletKey};
    #[laravel::test(app=crate::support::create_app)]
    async fn raw_balance_reader_preserves_actual_sqlite_cell_type_and_absence(
        _app: laravel::Application,
    ) {
        if laravel::db::default_connection().unwrap().driver() != laravel::db::Driver::Sqlite {
            laravel::db::default_connection()
                .unwrap()
                .schema()
                .create("testswallet_raw", |table| {
                    table.id();
                    table.text("balance").nullable();
                })
                .await
                .unwrap();
            laravel::db::table("testswallet_raw")
                .insert([
                    laravel::db::values! {id:1_i64,balance:Some("0001.00")},
                    laravel::db::values! {id:2_i64,balance:None::<String>},
                ])
                .await
                .unwrap();
            assert!(
                matches!(wallet_balance_value("wallet_raw",Some(&WalletKey::Integer(1))).await.unwrap(),Some(AttributeValue::Text(value)) if value=="0001.00")
            );
            assert!(matches!(
                wallet_balance_value("wallet_raw", Some(&WalletKey::Integer(2)))
                    .await
                    .unwrap(),
                Some(AttributeValue::Null)
            ));
            assert!(
                wallet_balance_value("wallet_raw", Some(&WalletKey::Integer(99)))
                    .await
                    .unwrap()
                    .is_none()
            );
            assert!(
                wallet_balance_value("missing_wallet_raw", Some(&WalletKey::Integer(1)))
                    .await
                    .is_err()
            );
            return;
        }
        laravel::db::query!("CREATE TABLE testswallet_raw(id INTEGER PRIMARY KEY,balance)")
            .statement()
            .await
            .unwrap();
        laravel::db::query!("INSERT INTO testswallet_raw(id,balance) VALUES(1,17),(2,'0001.00'),(3,1.25),(4,NULL),(5,'1234567890123456789012345678901234567890')").statement().await.unwrap();
        assert!(matches!(
            wallet_balance_value("wallet_raw", Some(&WalletKey::Integer(1)))
                .await
                .unwrap(),
            Some(AttributeValue::Integer(17))
        ));
        assert!(
            matches!(wallet_balance_value("wallet_raw",Some(&WalletKey::Integer(2))).await.unwrap(),Some(AttributeValue::Text(v)) if v=="0001.00")
        );
        assert!(
            matches!(wallet_balance_value("wallet_raw",Some(&WalletKey::Integer(3))).await.unwrap(),Some(AttributeValue::LegacyFloat(v)) if v==1.25)
        );
        assert!(matches!(
            wallet_balance_value("wallet_raw", Some(&WalletKey::Integer(4)))
                .await
                .unwrap(),
            Some(AttributeValue::Null)
        ));
        assert!(
            matches!(wallet_balance_value("wallet_raw",Some(&WalletKey::Text("5".into()))).await.unwrap(),Some(AttributeValue::Text(v)) if v=="1234567890123456789012345678901234567890")
        );
        assert!(
            wallet_balance_value("wallet_raw", Some(&WalletKey::Integer(99)))
                .await
                .unwrap()
                .is_none()
        );
        assert!(
            wallet_balance_value("wallet_raw", None)
                .await
                .unwrap()
                .is_none()
        );
        assert!(
            wallet_balance_value("missing_wallet_raw", Some(&WalletKey::Integer(1)))
                .await
                .is_err()
        );
    }
}

pub async fn delete_purchase_transfer(
    logical_table: &str,
    key: Option<&jwallet::state::WalletKey>,
) -> laravel::Result<u64> {
    let query = laravel::db::table(format!("tests{logical_table}"));
    let column = laravel::db::col("transfer_id");
    let query = match key {
        None => query.filter(column.is_null()),
        Some(jwallet::state::WalletKey::Integer(v)) => query.filter(column.eq(*v)),
        Some(jwallet::state::WalletKey::Text(v)) => query.filter(match v.parse::<i64>() {
            Ok(value) => column.eq(value),
            Err(_) => column.eq(v.clone()),
        }),
    };
    query.delete().await
}
