// Ported from bavix/laravel-wallet (MIT), commit 8d1b74ba3d24e98821fe4391633b7d910a91159a.
// Source: tests/Units/Service/StorageTest.php.
use jwallet::storage::{StorageService, StorageServiceLockDecorator};
use jwallet::{Error, ErrorKind};
type ScenarioError = Box<dyn std::error::Error + Send + Sync>;

#[laravel::test(app = crate::support::create_app)]
async fn test_flush(_app: laravel::Application) {
    let scenario: Result<(), ScenarioError> = async {
        let storage = laravel::resolve::<StorageService>()
            .await
            .map_err(Error::from_framework_transport)?;
        assert!(storage.sync("hello", 34).await?);
        assert!(storage.sync("world", 42).await?);
        assert_eq!(storage.get("world").await?, "42");
        assert_eq!(storage.get("hello").await?, "34");
        assert!(storage.flush().await?);
        storage.get("hello").await?;
        Ok(())
    }
    .await;
    let failure = scenario.unwrap_err();
    let error = failure
        .downcast_ref::<Error>()
        .expect("expected source RecordNotFound, not an unrelated transport error");
    assert_eq!(error.kind(), ErrorKind::RecordNotFound);
    assert_eq!(error.code(), "512");
}

#[laravel::test(app = crate::support::create_app)]
async fn test_decorator(_app: laravel::Application) {
    let scenario: Result<(), ScenarioError> = async {
        let storage = laravel::resolve::<StorageServiceLockDecorator>()
            .await
            .map_err(Error::from_framework_transport)?;
        assert!(storage.sync("hello", 34).await?);
        assert!(storage.sync("world", 42).await?);
        assert_eq!(storage.get("world").await?, "42");
        assert_eq!(storage.get("hello").await?, "34");
        assert!(storage.flush().await?);
        storage.get("hello").await?;
        Ok(())
    }
    .await;
    let failure = scenario.unwrap_err();
    let error = failure
        .downcast_ref::<Error>()
        .expect("expected source RecordNotFound, not an unrelated transport error");
    assert_eq!(error.kind(), ErrorKind::RecordNotFound);
    assert_eq!(error.code(), "512");
}

#[laravel::test(app = crate::support::create_app)]
async fn test_increase_decorator(_app: laravel::Application) {
    let storage = laravel::resolve::<StorageServiceLockDecorator>()
        .await
        .unwrap();
    storage
        .multi_sync(vec![("hello".to_owned(), 34.into())])
        .await
        .unwrap();
    assert_eq!(storage.get("hello").await.unwrap(), "34");
    assert_eq!(storage.increase("hello", 8).await.unwrap(), "42");
}
