//! Zero-duration service locks keep backend ownership separate from the source inner marker.
use jwallet::{Error, config::WalletLockConfig, database::ConnectionService, lock::LockService};
use laravel::{cache::Repository, config::cache::DatabaseStore, db};
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
    time::Duration,
};
fn memory_zero() -> laravel::Application {
    crate::support::app_builder()
        .with_config(|c, _| {
            c.set(WalletLockConfig {
                store: "memory".into(),
                ttl: Duration::ZERO,
            });
        })
        .create()
}
fn database_zero() -> laravel::Application {
    crate::support::app_builder()
        .with_config(|c, _| {
            c.cache.add_store(
                "zero_service",
                DatabaseStore::new()
                    .table("zero_values")
                    .lock_table("zero_locks"),
            );
            c.set(WalletLockConfig {
                store: "zero_service".into(),
                ttl: Duration::ZERO,
            });
        })
        .create()
}
async fn positive_readiness(cache: Repository) {
    let positive = LockService::new(
        laravel::resolve::<ConnectionService>()
            .await
            .unwrap()
            .into(),
        cache,
        Duration::from_secs(2),
    );
    let result = positive
        .block("positive-readiness", async || Ok(7))
        .await
        .unwrap();
    assert_eq!(result, 7);
}
#[laravel::test(app=crate::support::create_app)]
async fn default_positive_lease_retains_owner_reentrancy_and_return_identity(
    _app: laravel::Application,
) {
    let locks = laravel::resolve::<LockService>().await.unwrap();
    let returned = Arc::new(());
    let actual = locks
        .block("positive", async || {
            assert!(locks.is_blocked("positive"));
            locks.block("positive", async || Ok(returned.clone())).await
        })
        .await
        .unwrap();
    assert!(Arc::ptr_eq(&actual, &returned));
    assert!(!locks.is_blocked("positive"));
}
#[laravel::test(app=memory_zero)]
async fn zero_memory_returns_callback_value_marker_false_and_backend_reacquisition_fails_inside(
    _app: laravel::Application,
) {
    let cache = laravel::cache::store("memory").unwrap();
    positive_readiness(cache.clone()).await;
    let locks = laravel::resolve::<LockService>().await.unwrap();
    let value = Arc::new(());
    let called = AtomicUsize::new(0);
    let nested_called = AtomicBool::new(false);
    let contender = cache.lock("wallet_lock::zero-return", Duration::from_secs(30));
    let actual = locks
        .block("zero-return", async || {
            called.fetch_add(1, Ordering::SeqCst);
            assert!(!locks.is_blocked("zero-return"));
            assert!(contender.is_locked().await.unwrap());
            assert!(!contender.acquire().await.unwrap());
            assert!(
                locks
                    .block("zero-return", async || {
                        nested_called.store(true, Ordering::SeqCst);
                        Ok(())
                    })
                    .await
                    .is_err()
            );
            assert!(!nested_called.load(Ordering::SeqCst));
            Ok(value.clone())
        })
        .await
        .unwrap();
    assert!(Arc::ptr_eq(&actual, &value));
    assert_eq!(called.load(Ordering::SeqCst), 1);
    assert!(!locks.is_blocked("zero-return"));
    assert!(contender.acquire().await.unwrap());
    assert!(contender.release().await.unwrap());
}
#[laravel::test(app=memory_zero)]
async fn zero_callback_error_keeps_identity_and_releases_actual_backend(
    _app: laravel::Application,
) {
    let cache = laravel::cache::store("memory").unwrap();
    positive_readiness(cache.clone()).await;
    let locks = laravel::resolve::<LockService>().await.unwrap();
    let error = Error::runtime("actual zero callback failure");
    let actual = locks
        .block("zero-error", async || Err::<(), _>(error.clone()))
        .await
        .unwrap_err();
    assert!(
        actual.same_instance(&error),
        "unexpected actual error {actual:?}"
    );
    let contender = cache.lock("wallet_lock::zero-error", Duration::from_secs(30));
    assert!(contender.acquire().await.unwrap());
    assert!(contender.release().await.unwrap());
}
async fn transaction_table() {
    db::default_connection()
        .unwrap()
        .schema()
        .create("zero_transaction_probe", |table| {
            table.integer("id").primary();
            table.string("value");
        })
        .await
        .unwrap();
}
#[laravel::test(app=memory_zero)]
async fn zero_external_transaction_owner_can_release_retained_lease_before_commit(
    _app: laravel::Application,
) {
    let cache = laravel::cache::store("memory").unwrap();
    positive_readiness(cache.clone()).await;
    transaction_table().await;
    let locks = laravel::resolve::<LockService>().await.unwrap();
    let connection = laravel::resolve::<ConnectionService>().await.unwrap();
    let mut tx = db::begin().await.unwrap();
    tx.scope(async |_| {
        assert!(connection.get().in_transaction());
        assert_eq!(
            locks
                .block("zero-tx", async || {
                    assert!(!locks.is_blocked("zero-tx"));
                    db::table("zero_transaction_probe")
                        .insert(db::values! {id:1,value:"actual native transaction"})
                        .await
                        .map_err(Error::from_framework_transport)?;
                    Ok(11)
                })
                .await
                .unwrap(),
            11
        );
        Ok(())
    })
    .await
    .unwrap();
    assert!(!locks.is_blocked("zero-tx"));
    let contender = cache.lock("wallet_lock::zero-tx", Duration::from_secs(30));
    assert!(!contender.acquire().await.unwrap());
    // Native owner-token cleanup remains callable even though the zero inner marker is absent.
    locks.releases(&["zero-tx"]).await.unwrap();
    assert!(contender.acquire().await.unwrap());
    assert!(contender.release().await.unwrap());
    tx.commit().await.unwrap();
    assert_eq!(
        db::table("zero_transaction_probe").count().await.unwrap(),
        1
    );
}
#[laravel::test(app=memory_zero)]
async fn zero_external_transaction_lease_remains_owned_after_commit_until_explicit_release(
    _app: laravel::Application,
) {
    let cache = laravel::cache::store("memory").unwrap();
    positive_readiness(cache.clone()).await;
    let locks = laravel::resolve::<LockService>().await.unwrap();
    let mut tx = db::begin().await.unwrap();
    tx.scope(async |_| {
        locks
            .block("zero-after-commit", async || Ok(()))
            .await
            .unwrap();
        Ok(())
    })
    .await
    .unwrap();
    tx.commit().await.unwrap();
    assert!(!locks.is_blocked("zero-after-commit"));
    let contender = cache.lock("wallet_lock::zero-after-commit", Duration::from_secs(30));
    assert!(!contender.acquire().await.unwrap());
    locks.releases(&["zero-after-commit"]).await.unwrap();
    assert!(contender.acquire().await.unwrap());
    assert!(contender.release().await.unwrap());
}
#[laravel::test(app=database_zero)]
async fn zero_database_uses_actual_backend_one_day_lease_and_releases_after_callback(
    app: laravel::Application,
) {
    app.freeze_second();
    let connection = db::default_connection().unwrap();
    connection
        .schema()
        .create("zero_values", |t| {
            t.string("key").primary();
            t.medium_text("value");
            t.timestamp("expiration").index();
        })
        .await
        .unwrap();
    connection
        .schema()
        .create("zero_locks", |t| {
            t.string("key").primary();
            t.string("owner");
            t.timestamp("expiration").index();
        })
        .await
        .unwrap();
    let cache = laravel::cache::store("zero_service").unwrap();
    positive_readiness(cache.clone()).await;
    let locks = laravel::resolve::<LockService>().await.unwrap();
    assert_eq!(
        locks
            .block("database", async || {
                assert!(!locks.is_blocked("database"));
                let key = format!("{}wallet_lock::database", laravel::config().cache.prefix);
                let expiration = db::table("zero_locks")
                    .filter(db::col("key").eq(key))
                    .value::<laravel::time::Timestamp>("expiration")
                    .await
                    .map_err(Error::from_framework_transport)?
                    .unwrap();
                assert_eq!(
                    expiration.as_second() - laravel::now().timestamp().as_second(),
                    86_400
                );
                Ok(17)
            })
            .await
            .unwrap(),
        17
    );
    let contender = cache.lock("wallet_lock::database", Duration::from_secs(30));
    assert!(contender.acquire().await.unwrap());
    assert!(contender.release().await.unwrap());
}
