//! Configured wallet stores use actual framework cache repositories and locks.
use jwallet::{
    config::{WalletLockConfig, WalletStorageConfig},
    lock::LockService,
    storage::StorageService,
};
use laravel::config::cache::{DatabaseStore, StoreConfig};
use std::{
    sync::atomic::{AtomicBool, Ordering},
    time::Duration,
};

fn configured_app() -> laravel::Application {
    crate::support::app_builder()
        .with_config(|config, _| {
            config.cache.add_store("wallet_values", StoreConfig::Memory);
            config.cache.add_store("wallet_locks", StoreConfig::Memory);
            config.set(WalletStorageConfig {
                store: "wallet_values".into(),
                ttl: Some(Duration::from_secs(30)),
            });
            config.set(WalletLockConfig {
                store: "wallet_locks".into(),
                ttl: Duration::from_millis(30),
            });
        })
        .create()
}
fn zero_ttl_app() -> laravel::Application {
    crate::support::app_builder()
        .with_config(|config, _| {
            config.set(WalletStorageConfig {
                store: "memory".into(),
                ttl: Some(Duration::ZERO),
            });
        })
        .create()
}
fn database_app() -> laravel::Application {
    crate::support::app_builder()
        .with_config(|config, _| {
            config.cache.add_store(
                "wallet_database",
                DatabaseStore::new()
                    .table("wallet_cache_values")
                    .lock_table("wallet_cache_locks"),
            );
            config.set(WalletStorageConfig {
                store: "wallet_database".into(),
                ttl: Some(Duration::from_secs(30)),
            });
            config.set(WalletLockConfig {
                store: "wallet_database".into(),
                ttl: Duration::from_millis(30),
            });
        })
        .create()
}
#[laravel::test(app=configured_app)]
async fn named_storage_reads_preseeded_values_and_writes_only_the_selected_store(
    _app: laravel::Application,
) {
    let named = laravel::cache::store("wallet_values").unwrap();
    named
        .put("wallet_sg::preseed", "41.6", Duration::from_secs(30))
        .await
        .unwrap();
    assert_eq!(
        named
            .get::<String>("wallet_sg::preseed")
            .await
            .unwrap()
            .as_deref(),
        Some("41.6")
    );
    let storage = laravel::resolve::<StorageService>().await.unwrap();
    assert_eq!(storage.get("preseed").await.unwrap(), "42");
    storage.sync("written", 7).await.unwrap();
    assert_eq!(
        named
            .get::<String>("wallet_sg::written")
            .await
            .unwrap()
            .as_deref(),
        Some("7")
    );
    assert!(
        laravel::cache::store("memory")
            .unwrap()
            .get::<String>("wallet_sg::written")
            .await
            .unwrap()
            .is_none()
    );
}
async fn selected_lock_contends(store: &str) {
    let selected = laravel::cache::store(store).unwrap();
    let other = selected.lock("wallet_lock::configured", Duration::from_secs(30));
    assert!(other.acquire().await.unwrap());
    let called = AtomicBool::new(false);
    let locks = laravel::resolve::<LockService>().await.unwrap();
    let result = locks
        .block("configured", async || {
            called.store(true, Ordering::SeqCst);
            Ok(())
        })
        .await;
    assert!(
        result.is_err(),
        "the selected store's existing lease must prevent the callback"
    );
    assert!(!called.load(Ordering::SeqCst));
    assert!(other.release().await.unwrap());
    locks
        .block("configured", async || {
            assert!(
                selected
                    .lock("wallet_lock::configured", Duration::from_secs(1))
                    .is_locked()
                    .await
                    .unwrap()
            );
            assert!(
                !laravel::cache::store("memory")
                    .unwrap()
                    .lock("wallet_lock::configured", Duration::from_secs(1))
                    .is_locked()
                    .await
                    .unwrap()
            );
            Ok(())
        })
        .await
        .unwrap();
}
#[laravel::test(app=configured_app)]
async fn named_lock_store_honors_an_independently_acquired_backend_lease(
    _app: laravel::Application,
) {
    selected_lock_contends("wallet_locks").await;
}
#[laravel::test(app=zero_ttl_app)]
async fn configured_zero_storage_ttl_removes_values_instead_of_retaining_them(
    _app: laravel::Application,
) {
    let storage = laravel::resolve::<StorageService>().await.unwrap();
    storage.sync("zero_ttl", 5).await.unwrap();
    assert!(storage.get("zero_ttl").await.is_err());
    assert!(
        laravel::cache::store("memory")
            .unwrap()
            .get::<String>("wallet_sg::zero_ttl")
            .await
            .unwrap()
            .is_none()
    );
}
#[laravel::test(app=database_app)]
async fn database_store_uses_actual_cache_tables_for_values_and_lock_contention(
    _app: laravel::Application,
) {
    let connection = laravel::db::default_connection().unwrap();
    connection
        .schema()
        .create("wallet_cache_values", |table| {
            table.string("key").primary();
            table.medium_text("value");
            table.timestamp("expiration").index();
        })
        .await
        .unwrap();
    connection
        .schema()
        .create("wallet_cache_locks", |table| {
            table.string("key").primary();
            table.string("owner");
            table.timestamp("expiration").index();
        })
        .await
        .unwrap();
    let selected = laravel::cache::store("wallet_database").unwrap();
    selected
        .put("wallet_sg::database", "12", Duration::from_secs(30))
        .await
        .unwrap();
    assert_eq!(
        connection
            .table("wallet_cache_values")
            .count()
            .await
            .unwrap(),
        1
    );
    let storage = laravel::resolve::<StorageService>().await.unwrap();
    assert_eq!(storage.get("database").await.unwrap(), "12");
    storage.sync("second", 3).await.unwrap();
    assert_eq!(
        connection
            .table("wallet_cache_values")
            .count()
            .await
            .unwrap(),
        2
    );
    assert!(
        laravel::cache::store("memory")
            .unwrap()
            .get::<String>("wallet_sg::second")
            .await
            .unwrap()
            .is_none()
    );
    selected_lock_contends("wallet_database").await;
}
#[laravel::test(app=crate::support::create_app)]
async fn configuration_and_replaceable_commit_ports_are_resolvable_and_catalogued(
    _app: laravel::Application,
) {
    use jwallet::DeferredServiceProvider;
    use std::any::TypeId;
    let storage = laravel::resolve::<WalletStorageConfig>().await.unwrap();
    let lock = laravel::resolve::<WalletLockConfig>().await.unwrap();
    assert_eq!(storage.store, "memory");
    assert_eq!(storage.ttl, Some(Duration::from_secs(86_400)));
    assert_eq!(lock.store, "memory");
    assert_eq!(lock.ttl, Duration::from_secs(1));
    laravel::resolve::<dyn jwallet::projector::WalletBatchProjector>()
        .await
        .unwrap();
    laravel::resolve::<dyn jwallet::repository::WalletBalanceRepository>()
        .await
        .unwrap();
    let catalog = jwallet::JwalletServiceProvider.provides();
    for id in [
        TypeId::of::<WalletStorageConfig>(),
        TypeId::of::<WalletLockConfig>(),
        TypeId::of::<dyn jwallet::projector::WalletBatchProjector>(),
        TypeId::of::<dyn jwallet::repository::WalletBalanceRepository>(),
    ] {
        assert_eq!(
            catalog.iter().filter(|entry| entry.rust_type == id).count(),
            1
        );
    }
}
