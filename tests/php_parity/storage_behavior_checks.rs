//! Storage behavior against the real framework memory cache.
use jwallet::{ErrorKind, math::MathOperations, storage::StorageService};
use std::time::Duration;

async fn storage() -> StorageService {
    StorageService::new(
        laravel::resolve::<dyn MathOperations>()
            .await
            .unwrap()
            .into(),
        laravel::cache::store("memory").unwrap(),
        Duration::from_secs(86_400),
    )
}

#[laravel::test(app = crate::support::create_app)]
async fn rounds_exact_values_into_the_framework_cache(_app: laravel::Application) {
    let storage = storage().await;
    storage
        .multi_sync(vec![
            ("positive".into(), "2.5".into()),
            ("negative".into(), "-2.5".into()),
            (
                "large".into(),
                "99999999999999999999999999999999999999.5".into(),
            ),
        ])
        .await
        .unwrap();
    assert_eq!(storage.get("positive").await.unwrap(), "3");
    assert_eq!(storage.get("negative").await.unwrap(), "-3");
    assert_eq!(
        storage.get("large").await.unwrap(),
        "100000000000000000000000000000000000000"
    );
    assert_eq!(
        laravel::cache::store("memory")
            .unwrap()
            .get::<String>("wallet_sg::positive")
            .await
            .unwrap(),
        Some("3".into())
    );
}

#[laravel::test(app = crate::support::create_app)]
async fn invalid_batch_does_not_partially_overwrite_cache(_app: laravel::Application) {
    let storage = storage().await;
    storage.sync("existing", 17).await.unwrap();
    let failure = storage
        .multi_sync(vec![
            ("existing".into(), 8.into()),
            ("invalid".into(), "invalid amount".into()),
        ])
        .await
        .unwrap_err();
    assert_eq!(failure.kind(), ErrorKind::NumberFormat);
    assert_eq!(storage.get("existing").await.unwrap(), "17");
    assert_eq!(
        laravel::cache::store("memory")
            .unwrap()
            .get::<String>("wallet_sg::invalid")
            .await
            .unwrap(),
        None
    );
}

#[laravel::test(app = crate::support::create_app)]
async fn increases_round_after_exact_addition(_app: laravel::Application) {
    let storage = storage().await;
    storage.sync("positive", "1.4").await.unwrap();
    storage.sync("negative", "-2.5").await.unwrap();
    storage.sync("cross", 1).await.unwrap();
    assert_eq!(storage.increase("positive", "0.5").await.unwrap(), "2");
    assert_eq!(storage.increase("negative", "-0.5").await.unwrap(), "-4");
    assert_eq!(storage.increase("cross", "-0.5").await.unwrap(), "1");
    assert_eq!(storage.get("positive").await.unwrap(), "2");
    assert_eq!(storage.get("negative").await.unwrap(), "-4");
}

#[laravel::test(app = crate::support::create_app)]
async fn flush_clears_the_store_and_missing_values_are_typed(_app: laravel::Application) {
    let storage = storage().await;
    let cache = laravel::cache::store("memory").unwrap();
    cache
        .put("unrelated", "retained", Duration::from_secs(60))
        .await
        .unwrap();
    storage.sync("known", 34).await.unwrap();
    assert!(storage.flush().await.unwrap());
    assert_eq!(cache.get::<String>("unrelated").await.unwrap(), None);
    let failure = storage.get("known").await.unwrap_err();
    assert_eq!(failure.kind(), ErrorKind::RecordNotFound);
    assert_eq!(failure.code(), "512");
}

#[laravel::test(app = crate::support::create_app)]
async fn integrity_forget_is_scoped_to_one_wallet_and_preserves_active_lock(
    _app: laravel::Application,
) {
    let storage = storage().await;
    let cache = laravel::cache::store("memory").unwrap();
    let lock = cache.lock("wallet_lock::first", Duration::from_secs(30));
    assert!(lock.acquire().await.unwrap());
    storage.sync("first", 10).await.unwrap();
    storage.sync("second", 20).await.unwrap();
    cache
        .put("unrelated", "marker", Duration::from_secs(60))
        .await
        .unwrap();
    assert!(storage.forget("first").await.unwrap());
    assert_eq!(
        storage.get("first").await.unwrap_err().kind(),
        ErrorKind::RecordNotFound
    );
    assert_eq!(storage.get("second").await.unwrap(), "20");
    assert_eq!(
        cache.get::<String>("unrelated").await.unwrap().as_deref(),
        Some("marker")
    );
    assert!(
        !cache
            .lock("wallet_lock::first", Duration::from_secs(30))
            .acquire()
            .await
            .unwrap()
    );
    assert!(lock.release().await.unwrap());
}
