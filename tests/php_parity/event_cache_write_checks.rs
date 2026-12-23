//! UNREGISTERED / UNEXECUTED regression: actual native cache + actual SQL.
//! Pinned Regulator.committing updates cache via Bookkeeper.multiIncrease;
//! Regulator.committed fills/syncs model originals + assembles events, with NO
//! extra Bookkeeper.sync. The genuine non-native fallback is a separate path.
use crate::support::users::UserFactory;
use jwallet::{
    Error, NumberInput,
    bookkeeper::BookkeeperService,
    database::ConnectionService,
    storage::{StorageOperations, StorageService},
};
use std::sync::{Arc, Mutex};
#[derive(Debug)]
struct SyncCall {
    inside_transaction: bool,
    key: String,
    value: NumberInput,
}
struct ObservedStorage {
    inner: Arc<StorageService>,
    connection: laravel::db::AnyConnection,
    sync_calls: Mutex<Vec<SyncCall>>,
    multi_sync_phases: Mutex<Vec<bool>>,
}
#[async_trait::async_trait]
impl StorageOperations for ObservedStorage {
    async fn sync(&self, key: &str, value: NumberInput) -> Result<bool, Error> {
        self.sync_calls.lock().unwrap().push(SyncCall {
            inside_transaction: self.connection.in_transaction(),
            key: key.to_owned(),
            value: value.clone(),
        });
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
        self.multi_sync_phases
            .lock()
            .unwrap()
            .push(self.connection.in_transaction());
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
fn app() -> laravel::Application {
    crate::support::app_builder()
        .with_services(|services| {
            services.singleton(async |app| {
                Ok(ObservedStorage {
                    inner: app.resolve::<StorageService>().await?,
                    connection: app.resolve::<ConnectionService>().await?.get().clone(),
                    sync_calls: Mutex::default(),
                    multi_sync_phases: Mutex::default(),
                })
            });
            services.singleton_as(async |app| {
                Ok(app.resolve::<ObservedStorage>().await? as Arc<dyn StorageOperations>)
            });
        })
        .create()
}
#[laravel::test(app=app)]
async fn native_commit_does_not_repeat_cache_sync_after_precommit_balance_update(
    _app: laravel::Application,
) {
    let user = UserFactory::create().await.unwrap();
    let wallet = user.wallet().await.unwrap();
    wallet.save_or_fail().await.unwrap();
    let bookkeeper = laravel::resolve::<BookkeeperService>().await.unwrap();
    assert_eq!(bookkeeper.amount(&wallet).await.unwrap(), "0"); // actual cache readiness
    let observed = laravel::resolve::<ObservedStorage>().await.unwrap();
    observed.sync_calls.lock().unwrap().clear();
    observed.multi_sync_phases.lock().unwrap().clear();
    laravel::db::transaction(async |_tx| {
        user.deposit(20).await?;
        user.deposit(10).await?;
        assert_eq!(user.balance_int().await?, 30);
        assert!(observed.sync_calls.lock().unwrap().is_empty());
        Ok(())
    })
    .await
    .unwrap();
    #[derive(laravel::db::FromRow)]
    struct Row {
        balance: String,
    }
    let id = match wallet.key() {
        Some(jwallet::state::WalletKey::Integer(id)) => id,
        _ => panic!("persisted key"),
    };
    let row = laravel::db::table(jwallet::persistence::physical(&wallet.get_table()))
        .filter(laravel::db::col("id").eq(id))
        .get::<Row>()
        .await
        .unwrap()
        .pop()
        .unwrap();
    assert_eq!(row.balance, "30");
    assert_eq!(observed.inner.get(&wallet.uuid()).await.unwrap(), "30"); // real framework cache
    assert_eq!(bookkeeper.amount(&wallet).await.unwrap(), "30");
    let phases = observed.multi_sync_phases.lock().unwrap().clone();
    assert!(
        !phases.is_empty() && phases.iter().all(|inside| *inside),
        "actual precommit writes: {phases:?}"
    );
    let calls = observed.sync_calls.lock().unwrap();
    // Keep concrete phase/key/value available in the actual failure diagnostic.
    let actual: Vec<_> = calls
        .iter()
        .map(|call| (call.inside_transaction, call.key.as_str(), &call.value))
        .collect();
    assert_eq!(
        calls.len(),
        0,
        "unexpected extra explicit cache sync: {actual:?}"
    );
}
