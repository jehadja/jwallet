//! Shared fixture and assertion boundaries; wallet behavior belongs to Jwallet.

#[path = "../../../tests/support/arrays.rs"]
mod arrays;
#[path = "../../../tests/support/buyers.rs"]
pub mod buyers;
#[cfg(test)]
#[path = "../../../tests/support/cast_routes.rs"]
mod cast_routes;
#[path = "../../../tests/support/casts.rs"]
mod casts;
#[cfg(test)]
#[path = "../../../tests/support/error_transport_checks.rs"]
mod error_transport_checks;
#[path = "wallet_financial_events.rs"]
pub mod events;
#[path = "wallet_financial_exchange.rs"]
pub mod exchange;
#[path = "wallet_financial_extensions.rs"]
pub mod extensions;
#[path = "../../../tests/support/fixture_inputs.rs"]
pub mod fixture_inputs;
#[path = "../../../tests/support/item_policies.rs"]
pub mod item_policies;
#[path = "../../../tests/support/items.rs"]
pub mod items;
#[path = "../../../tests/support/managers.rs"]
pub mod managers;
#[path = "../../../tests/support/matchers.rs"]
mod matchers;
#[path = "../../../tests/support/models.rs"]
pub mod models;
#[path = "../../../tests/support/native.rs"]
mod native;
#[path = "../../../tests/support/native_fixtures.rs"]
pub mod native_fixtures;
#[path = "../../../tests/support/native_identity.rs"]
mod native_identity;
#[path = "../../../tests/support/numeric_hosts.rs"]
pub mod numeric_hosts;
#[cfg(test)]
#[path = "../../../tests/support/numeric_routes.rs"]
mod numeric_routes;
#[path = "../../../tests/support/payables.rs"]
mod payables;
#[cfg(test)]
#[path = "../../../tests/support/record_checks.rs"]
mod record_checks;
#[path = "../../../tests/support/user_cashier.rs"]
pub mod user_cashier;
#[path = "../../../tests/support/user_confirm.rs"]
pub mod user_confirm;
#[path = "../../../tests/support/user_dynamic.rs"]
pub mod user_dynamic;
#[path = "../../../tests/support/user_float.rs"]
pub mod user_float;
#[path = "../../../tests/support/user_multi.rs"]
pub mod user_multi;
#[path = "../../../tests/support/users.rs"]
pub mod users;

pub use arrays::{php_array_merge, php_array_same, php_array_subtract};
pub use casts::{php_float, php_int};
pub use matchers::{php_integer_balance_is_positive, php_message_strict_pattern, php_number_int};
pub use native::{
    delete_purchase_transfer, native_transaction_is_active, purchase_transfer_exists,
    wallet_balance_value,
};

/// Preserve the explicit `(int) $wallet->getKey()` source boundary without saving it.
pub fn php_wallet_key_int(value: Option<jwallet::state::WalletKey>) -> i64 {
    match value {
        None => 0,
        Some(jwallet::state::WalletKey::Integer(key)) => key,
        Some(jwallet::state::WalletKey::Text(key)) => php_int(&key),
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum TestBackend {
    Sqlite,
    Postgres,
    MySql,
}
struct TestDatabase {
    backend: TestBackend,
    connection: String,
    url: String,
}
fn test_database(
    connection: Option<String>,
    url: Option<String>,
) -> Result<TestDatabase, &'static str> {
    let (connection, url) = match (connection, url) {
        (None, None) => ("sqlite".into(), "sqlite::memory:".into()),
        (Some(connection), Some(url)) => (connection, url),
        _ => return Err("Set both JWALLET_TEST_DB_CONNECTION and JWALLET_TEST_DATABASE_URL"),
    };
    let backend = match connection.as_str() {
        "sqlite" if url == "sqlite::memory:" => TestBackend::Sqlite,
        "postgres" | "pgsql"
            if url.starts_with("postgres://") || url.starts_with("postgresql://") =>
        {
            TestBackend::Postgres
        }
        "mysql" | "mariadb" if url.starts_with("mysql://") || url.starts_with("mariadb://") => {
            TestBackend::MySql
        }
        _ => return Err("Unsupported test backend or mismatched test database URL"),
    };
    Ok(TestDatabase {
        backend,
        connection,
        url,
    })
}
fn test_env(name: &str) -> Option<String> {
    match std::env::var(name) {
        Ok(value) => Some(value),
        Err(std::env::VarError::NotPresent) => None,
        Err(_) => panic!("Test database settings must be valid Unicode"),
    }
}

/// Build a real isolated host. External URLs must point at a disposable test server
/// whose user can create namespaces. Each application owns a fresh schema/database;
/// the external runner owns final server teardown. Credentials are never printed.
pub fn app_builder() -> laravel::foundation::ApplicationBuilder {
    let database = test_database(
        test_env("JWALLET_TEST_DB_CONNECTION"),
        test_env("JWALLET_TEST_DATABASE_URL"),
    )
    .expect("valid paired test database settings");
    let backend = database.backend;
    let namespace = format!(
        "jwallet_test_{}",
        laravel::str::uuid().to_string().replace('-', "")
    );
    assert!(
        namespace
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'_')
    );
    laravel::Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_envs([
            ("DB_CONNECTION".to_owned(),database.connection),
            ("DATABASE_URL".to_owned(),database.url),
            ("DB_MAX_CONNECTIONS".to_owned(),"1".to_owned()),
        ])
        .with_config(move |configuration, _env| {
            let name=configuration.database.default.clone();
            let connection=configuration.database.connections.remove(&name).expect("configured isolated test database");
            use laravel::db::sqlx::AssertSqlSafe;
            let connection=match backend {
                TestBackend::Sqlite=>connection.initialize("PRAGMA foreign_keys = OFF"),
                // Only this generated, validated identifier enters trusted SQL; URL
                // contents and fixture values never enter these statement strings.
                TestBackend::Postgres=>connection
                    .initialize(AssertSqlSafe(format!("CREATE SCHEMA IF NOT EXISTS \"{namespace}\"")))
                    .initialize(AssertSqlSafe(format!("SET search_path TO \"{namespace}\""))),
                TestBackend::MySql=>connection
                    .initialize(AssertSqlSafe(format!("CREATE DATABASE IF NOT EXISTS `{namespace}` CHARACTER SET utf8mb4 COLLATE utf8mb4_unicode_ci")))
                    .initialize(AssertSqlSafe(format!("USE `{namespace}`"))),
            };
            configuration.database.add_connection(name,connection);
        })
        .with_providers(|providers| {
            providers.add(jwallet::JwalletServiceProvider);
            providers.add(models::TestFixtureProvider);
        })
}

pub fn create_app() -> laravel::Application {
    app_builder().create()
}

#[cfg(test)]
mod backend_readiness_checks {
    use super::*;
    #[test]
    fn optional_database_profile_requires_a_matching_complete_pair() {
        let default = test_database(None, None).unwrap();
        assert!(default.backend == TestBackend::Sqlite);
        assert_eq!(default.url, "sqlite::memory:");
        assert!(test_database(Some("postgres".into()), None).is_err());
        assert!(test_database(None, Some("postgres://localhost/unused".into())).is_err());
        assert!(
            test_database(
                Some("postgres".into()),
                Some("mysql://localhost/unused".into())
            )
            .is_err()
        );
        assert!(
            test_database(
                Some("postgres".into()),
                Some("postgres://localhost/unused".into())
            )
            .unwrap()
            .backend
                == TestBackend::Postgres
        );
        assert!(
            test_database(
                Some("mysql".into()),
                Some("mysql://localhost/unused".into())
            )
            .unwrap()
            .backend
                == TestBackend::MySql
        );
        assert!(
            test_database(
                Some("mariadb".into()),
                Some("mariadb://localhost/unused".into())
            )
            .unwrap()
            .backend
                == TestBackend::MySql
        );
    }
    #[laravel::test(app=crate::support::create_app)]
    async fn portable_fixture_tables_retain_ids_json_and_native_timestamps(
        _app: laravel::Application,
    ) {
        let user = super::buyers::BuyerFactory::create().await.unwrap();
        let item = super::items::ItemFactory::create("portable fixture", 42, 3)
            .await
            .unwrap();
        assert!(user.key() > 0);
        assert!(item.record.as_ref().unwrap().id > 0);
        let record = item.record.unwrap();
        assert_eq!(record.price, 42);
        assert_eq!(record.quantity, 3);
        let timestamp = laravel::now().timestamp();
        laravel::db::table("testsitems").filter(laravel::db::col("id").eq(record.id)).update(laravel::db::values!{prices:Some(serde_json::json!({"USD":"0001.25"})),created_at:timestamp}).await.unwrap();
        let loaded = super::items::ItemRecord::find(record.id)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(loaded.prices, Some(serde_json::json!({"USD":"0001.25"})));
        assert_eq!(loaded.created_at, Some(timestamp));
    }
    #[laravel::test]
    async fn independently_built_apps_have_isolated_fixture_rows() {
        let first = crate::support::create_app();
        let second = crate::support::create_app();
        first
            .scope(async || {
                super::buyers::BuyerFactory::create().await.unwrap();
                assert_eq!(laravel::db::table("testsusers").count().await.unwrap(), 1);
            })
            .await;
        second
            .scope(async || {
                assert_eq!(laravel::db::table("testsusers").count().await.unwrap(), 0);
                super::buyers::BuyerFactory::create().await.unwrap();
            })
            .await;
        first
            .scope(async || {
                assert_eq!(laravel::db::table("testsusers").count().await.unwrap(), 1);
            })
            .await;
    }
}

#[cfg(test)]
#[path = "../../../tests/support/storage_ttl_checks.rs"]
mod storage_ttl_checks;
