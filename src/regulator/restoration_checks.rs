use super::*;
use crate::{NumberInput, storage::StorageOperations};
use std::sync::atomic::AtomicBool;

fn app() -> laravel::Application {
    laravel::Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_envs([
            ("DB_CONNECTION", "sqlite"),
            ("DATABASE_URL", "sqlite::memory:"),
        ])
        .with_providers(|providers| {
            providers.add(crate::JwalletServiceProvider);
        })
        .create()
}
struct SuspendedFirstSync {
    inner: Arc<dyn StorageOperations>,
    first: AtomicBool,
    entered: tokio::sync::Notify,
}
#[async_trait::async_trait]
impl StorageOperations for SuspendedFirstSync {
    async fn sync(&self, key: &str, value: NumberInput) -> Result<bool, Error> {
        self.inner.sync(key, value).await
    }
    async fn get(&self, key: &str) -> Result<String, Error> {
        self.inner.get(key).await
    }
    async fn forget(&self, key: &str) -> Result<bool, Error> {
        self.inner.forget(key).await
    }
    async fn flush(&self) -> Result<bool, Error> {
        self.inner.flush().await
    }
    async fn multi_get(&self, keys: &[String]) -> Result<Vec<(String, String)>, Error> {
        self.inner.multi_get(keys).await
    }
    async fn multi_sync(&self, values: Vec<(String, NumberInput)>) -> Result<bool, Error> {
        if self.first.swap(false, Ordering::AcqRel) {
            self.entered.notify_one();
            std::future::pending::<()>().await;
        }
        self.inner.multi_sync(values).await
    }
    async fn increase(&self, key: &str, value: NumberInput) -> Result<String, Error> {
        self.inner.increase(key, value).await
    }
    async fn multi_increase(
        &self,
        values: Vec<(String, NumberInput)>,
    ) -> Result<Vec<(String, String)>, Error> {
        self.inner.multi_increase(values).await
    }
}

#[laravel::test(app=app)]
async fn cancellation_of_one_restore_waiter_keeps_values_for_the_next_waiter(
    _app: laravel::Application,
) {
    let actual: Arc<crate::storage::StorageService> =
        laravel::resolve::<crate::storage::StorageService>()
            .await
            .unwrap()
            .into();
    let actual: Arc<dyn StorageOperations> = actual;
    actual.sync("restoration-wallet", 5.into()).await.unwrap();
    let suspended = Arc::new(SuspendedFirstSync {
        inner: actual.clone(),
        first: AtomicBool::new(true),
        entered: tokio::sync::Notify::new(),
    });
    let bookkeeper = Arc::new(BookkeeperService::new(
        suspended.clone(),
        laravel::resolve::<crate::lock::LockService>()
            .await
            .unwrap()
            .into(),
    ));
    let restoration = Arc::new(BalanceRestoration {
        bookkeeper,
        previous: Mutex::new(Some(vec![("restoration-wallet".into(), 0.into())])),
        finished: tokio::sync::Mutex::default(),
    });
    let waiting = restoration.clone();
    let task = laravel::task::spawn(async move { waiting.restore().await });
    tokio::time::timeout(
        std::time::Duration::from_secs(3),
        suspended.entered.notified(),
    )
    .await
    .expect("first restoration reaches the real cache-write boundary");
    task.abort();
    assert!(task.await.unwrap_err().is_cancelled());
    assert_eq!(actual.get("restoration-wallet").await.unwrap(), "5");
    restoration.restore().await.unwrap();
    assert_eq!(
        actual.get("restoration-wallet").await.unwrap(),
        "0",
        "another waiter must still own the original cached value"
    );
}
