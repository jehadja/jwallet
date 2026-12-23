//! Nullable wallet cache lifetime through the actual configured framework repository.
use jwallet::{config::WalletStorageConfig, storage::StorageService};
use laravel::{
    cache::{MemoryStore, Store},
    config::cache::{DatabaseStore, StoreConfig},
    db,
};
use std::{
    fmt,
    sync::{Arc, Mutex},
    time::Duration,
};

#[derive(Clone, Debug, PartialEq, Eq)]
enum Call {
    Get(String),
    Many(Vec<String>),
    Put(String, Duration),
    PutMany(Vec<String>, Duration),
    Forget(String),
    Forever(String, String),
    ForeverMany(Vec<String>),
}
#[derive(Debug)]
struct CacheFailure(Arc<()>);
impl fmt::Display for CacheFailure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("selected cache failure")
    }
}
impl std::error::Error for CacheFailure {}
#[derive(Clone, Default)]
struct ProbeStore {
    values: MemoryStore,
    calls: Arc<Mutex<Vec<Call>>>,
    failure: Arc<()>,
}
impl Store for ProbeStore {
    async fn get(&self, key: &str) -> laravel::Result<Option<String>> {
        self.calls.lock().unwrap().push(Call::Get(key.into()));
        self.values.get(key).await
    }
    async fn many(&self, keys: &[String]) -> laravel::Result<Vec<Option<String>>> {
        self.calls.lock().unwrap().push(Call::Many(keys.to_vec()));
        self.values.many(keys).await
    }
    async fn put(&self, key: &str, value: String, ttl: Duration) -> laravel::Result<()> {
        self.calls.lock().unwrap().push(Call::Put(key.into(), ttl));
        if key.ends_with("failure") {
            return Err(CacheFailure(self.failure.clone()).into());
        }
        self.values.put(key, value, ttl).await
    }
    async fn put_many(&self, values: Vec<(String, String)>, ttl: Duration) -> laravel::Result<()> {
        self.calls.lock().unwrap().push(Call::PutMany(
            values.iter().map(|(key, _)| key.clone()).collect(),
            ttl,
        ));
        if values.iter().any(|(key, _)| key.ends_with("failure")) {
            return Err(CacheFailure(self.failure.clone()).into());
        }
        self.values.put_many(values, ttl).await
    }
    async fn forever(&self, key: &str, value: String) -> laravel::Result<bool> {
        self.calls
            .lock()
            .unwrap()
            .push(Call::Forever(key.into(), value.clone()));
        if key.ends_with("failure") {
            return Err(CacheFailure(self.failure.clone()).into());
        }
        self.values.forever(key, value).await?;
        Ok(!key.ends_with("declined"))
    }
    async fn forever_many(&self, values: Vec<(String, String)>) -> laravel::Result<bool> {
        self.calls.lock().unwrap().push(Call::ForeverMany(
            values.iter().map(|(key, _)| key.clone()).collect(),
        ));
        let mut accepted = true;
        for (key, value) in values {
            let stored = self.forever(&key, value).await?;
            accepted &= stored;
        }
        Ok(accepted)
    }
    async fn add(&self, key: &str, value: String, ttl: Duration) -> laravel::Result<bool> {
        self.values.add(key, value, ttl).await
    }
    async fn increment(&self, key: &str, by: i64) -> laravel::Result<Option<i64>> {
        self.values.increment(key, by).await
    }
    async fn forget(&self, key: &str) -> laravel::Result<bool> {
        self.calls.lock().unwrap().push(Call::Forget(key.into()));
        self.values.forget(key).await
    }
    async fn flush(&self) -> laravel::Result<()> {
        self.values.flush().await
    }
}
fn memory_none() -> laravel::Application {
    super::app_builder()
        .with_config(|c, _| {
            c.set(WalletStorageConfig {
                store: "memory".into(),
                ttl: None,
            });
        })
        .create()
}
fn database_none() -> laravel::Application {
    super::app_builder()
        .with_config(|c, _| {
            c.cache.add_store(
                "ttl_database",
                DatabaseStore::new()
                    .table("ttl_cache_values")
                    .lock_table("ttl_cache_locks"),
            );
            c.set(WalletStorageConfig {
                store: "ttl_database".into(),
                ttl: None,
            });
        })
        .create()
}
fn probe_app(ttl: Option<Duration>) -> laravel::Application {
    super::app_builder()
        .with_config(move |c, _| {
            c.cache.prefix = "ttl_".into();
            c.cache.add_store("selected", StoreConfig::custom("probe"));
            c.set(WalletStorageConfig {
                store: "selected".into(),
                ttl,
            });
        })
        .with_services(|s| {
            s.singleton(async |_| Ok(ProbeStore::default()));
            s.cache().extend(
                "probe",
                |s, _| async move { s.resolve::<ProbeStore>().await },
            );
        })
        .create()
}
fn finite_probe() -> laravel::Application {
    probe_app(Some(Duration::from_secs(30)))
}
fn zero_probe() -> laravel::Application {
    probe_app(Some(Duration::ZERO))
}

#[test]
fn configured_default_is_some_one_day_and_lock_lifetime_remains_finite() {
    assert_eq!(
        WalletStorageConfig::default().ttl,
        Some(Duration::from_secs(86_400))
    );
    assert_eq!(
        jwallet::config::WalletLockConfig::default().ttl,
        Duration::from_secs(1)
    );
}
#[laravel::test(app=memory_none)]
async fn none_single_rounds_and_retains_actual_memory_value_after_time_advance(
    app: laravel::Application,
) {
    app.freeze_second();
    let storage = laravel::resolve::<StorageService>().await.unwrap();
    assert!(storage.sync("one", "41.6").await.unwrap());
    assert_eq!(storage.get("one").await.unwrap(), "42");
    app.travel(Duration::from_secs(315_360_001));
    assert_eq!(storage.get("one").await.unwrap(), "42");
}
#[laravel::test(app=memory_none)]
async fn none_batch_rounds_before_write_and_retains_both_actual_values(app: laravel::Application) {
    app.freeze_second();
    let storage = laravel::resolve::<StorageService>().await.unwrap();
    assert!(
        storage
            .multi_sync(vec![
                ("a".into(), "7.4".into()),
                ("b".into(), "-8.5".into())
            ])
            .await
            .unwrap()
    );
    assert_eq!(
        storage.multi_get(&["a".into(), "b".into()]).await.unwrap(),
        vec![("a".into(), "7".into()), ("b".into(), "-9".into())]
    );
    app.travel(Duration::from_secs(315_360_001));
    assert_eq!(
        storage.multi_get(&["a".into(), "b".into()]).await.unwrap(),
        vec![("a".into(), "7".into()), ("b".into(), "-9".into())]
    );
}
#[laravel::test(app=database_none)]
async fn none_database_uses_actual_backend_ten_year_expiration(app: laravel::Application) {
    app.freeze_second();
    let connection = db::default_connection().unwrap();
    connection
        .schema()
        .create("ttl_cache_values", |t| {
            t.string("key").primary();
            t.medium_text("value");
            t.timestamp("expiration").index();
        })
        .await
        .unwrap();
    connection
        .schema()
        .create("ttl_cache_locks", |t| {
            t.string("key").primary();
            t.string("owner");
            t.timestamp("expiration").index();
        })
        .await
        .unwrap();
    let storage = laravel::resolve::<StorageService>().await.unwrap();
    storage.sync("one", 42).await.unwrap();
    let expiry = db::table("ttl_cache_values")
        .value::<laravel::time::Timestamp>("expiration")
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        expiry.as_second() - laravel::now().timestamp().as_second(),
        315_360_000
    );
}
#[laravel::test(app=finite_probe)]
async fn one_key_uses_selected_actual_get_and_put_overrides(_app: laravel::Application) {
    let storage = laravel::resolve::<StorageService>().await.unwrap();
    let probe = laravel::resolve::<ProbeStore>().await.unwrap();
    assert!(storage.sync("one", "41.6").await.unwrap());
    assert_eq!(storage.get("one").await.unwrap(), "42");
    assert_eq!(
        *probe.calls.lock().unwrap(),
        vec![
            Call::Put("ttl_wallet_sg::one".into(), Duration::from_secs(30)),
            Call::Get("ttl_wallet_sg::one".into())
        ]
    );
}
#[laravel::test(app=finite_probe)]
async fn multiple_keys_use_selected_actual_many_overrides(_app: laravel::Application) {
    let storage = laravel::resolve::<StorageService>().await.unwrap();
    let probe = laravel::resolve::<ProbeStore>().await.unwrap();
    storage
        .multi_sync(vec![("a".into(), 1.into()), ("b".into(), 2.into())])
        .await
        .unwrap();
    assert_eq!(
        storage.multi_get(&["a".into(), "b".into()]).await.unwrap(),
        vec![("a".into(), "1".into()), ("b".into(), "2".into())]
    );
    let keys = vec!["ttl_wallet_sg::a".into(), "ttl_wallet_sg::b".into()];
    assert_eq!(
        *probe.calls.lock().unwrap(),
        vec![
            Call::PutMany(keys.clone(), Duration::from_secs(30)),
            Call::Many(keys)
        ]
    );
}
#[laravel::test(app=zero_probe)]
async fn zero_returns_actual_forget_bool_and_visits_all_batch_keys(_app: laravel::Application) {
    let selected = laravel::cache::store("selected").unwrap();
    selected
        .put("wallet_sg::present", 1, Duration::from_secs(30))
        .await
        .unwrap();
    let storage = laravel::resolve::<StorageService>().await.unwrap();
    let probe = laravel::resolve::<ProbeStore>().await.unwrap();
    assert!(storage.sync("present", 2).await.unwrap());
    assert!(!storage.sync("absent", 2).await.unwrap());
    selected
        .put("wallet_sg::last", 1, Duration::from_secs(30))
        .await
        .unwrap();
    probe.calls.lock().unwrap().clear();
    let accepted = storage
        .multi_sync(vec![
            ("missing".into(), 2.into()),
            ("last".into(), 2.into()),
        ])
        .await
        .unwrap();
    assert_eq!(
        *probe.calls.lock().unwrap(),
        vec![
            Call::Forget("ttl_wallet_sg::missing".into()),
            Call::Forget("ttl_wallet_sg::last".into())
        ]
    );
    assert!(!accepted);
    assert!(storage.get("last").await.is_err());
}
#[laravel::test(app=finite_probe)]
async fn invalid_second_amount_performs_no_backend_write(_app: laravel::Application) {
    let storage = laravel::resolve::<StorageService>().await.unwrap();
    let probe = laravel::resolve::<ProbeStore>().await.unwrap();
    assert!(
        storage
            .multi_sync(vec![
                ("valid".into(), 4.into()),
                ("invalid".into(), "not-a-number".into())
            ])
            .await
            .is_err()
    );
    assert!(probe.calls.lock().unwrap().is_empty());
}
#[laravel::test(app=finite_probe)]
async fn selected_store_failure_retains_its_actual_payload(_app: laravel::Application) {
    let storage = laravel::resolve::<StorageService>().await.unwrap();
    let probe = laravel::resolve::<ProbeStore>().await.unwrap();
    let error = storage.sync("failure", 1).await.unwrap_err();
    let actual = error.native_error::<CacheFailure>().unwrap();
    assert!(Arc::ptr_eq(&actual.0, &probe.failure));
}

fn none_probe() -> laravel::Application {
    probe_app(None)
}
#[laravel::test(app = none_probe)]
async fn none_single_preserves_custom_forever_false_and_actual_rounded_input(
    _app: laravel::Application,
) {
    let storage = laravel::resolve::<StorageService>().await.unwrap();
    let probe = laravel::resolve::<ProbeStore>().await.unwrap();
    assert!(!storage.sync("declined", "41.6").await.unwrap());
    assert_eq!(
        *probe.calls.lock().unwrap(),
        vec![Call::Forever(
            "ttl_wallet_sg::declined".into(),
            "\"42\"".into()
        )]
    );
    assert_eq!(
        probe.values.get("ttl_wallet_sg::declined").await.unwrap(),
        Some("\"42\"".into())
    );
}
#[laravel::test(app = none_probe)]
async fn none_batch_uses_custom_batch_hook_and_preserves_false_without_skipping_later_keys(
    _app: laravel::Application,
) {
    let storage = laravel::resolve::<StorageService>().await.unwrap();
    let probe = laravel::resolve::<ProbeStore>().await.unwrap();
    assert!(
        !storage
            .multi_sync(vec![
                ("declined".into(), "7.4".into()),
                ("later".into(), "-8.5".into())
            ])
            .await
            .unwrap()
    );
    assert_eq!(
        *probe.calls.lock().unwrap(),
        vec![
            Call::ForeverMany(vec![
                "ttl_wallet_sg::declined".into(),
                "ttl_wallet_sg::later".into()
            ]),
            Call::Forever("ttl_wallet_sg::declined".into(), "\"7\"".into()),
            Call::Forever("ttl_wallet_sg::later".into(), "\"-9\"".into()),
        ]
    );
    assert_eq!(
        probe
            .values
            .many(&[
                "ttl_wallet_sg::declined".into(),
                "ttl_wallet_sg::later".into()
            ])
            .await
            .unwrap(),
        vec![Some("\"7\"".into()), Some("\"-9\"".into())]
    );
}

#[derive(Default)]
struct DecliningStore {
    probe: ProbeStore,
    single: std::sync::atomic::AtomicUsize,
    batch: std::sync::atomic::AtomicUsize,
    clear: std::sync::atomic::AtomicUsize,
}
impl Store for DecliningStore {
    async fn get(&self, k: &str) -> laravel::Result<Option<String>> {
        self.probe.get(k).await
    }
    async fn many(&self, k: &[String]) -> laravel::Result<Vec<Option<String>>> {
        self.probe.many(k).await
    }
    async fn put(&self, k: &str, v: String, t: Duration) -> laravel::Result<()> {
        self.probe.put(k, v, t).await
    }
    async fn put_many(&self, v: Vec<(String, String)>, t: Duration) -> laravel::Result<()> {
        self.probe.put_many(v, t).await
    }
    async fn put_with_result(&self, k: &str, v: String, t: Duration) -> laravel::Result<bool> {
        self.single
            .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        self.probe.put(k, v, t).await?;
        Ok(false)
    }
    async fn put_many_with_result(
        &self,
        v: Vec<(String, String)>,
        t: Duration,
    ) -> laravel::Result<bool> {
        self.batch.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        self.probe.put_many(v, t).await?;
        Ok(false)
    }
    async fn clear_with_result(&self) -> laravel::Result<bool> {
        self.clear.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        self.probe.flush().await?;
        Ok(false)
    }
    async fn add(&self, k: &str, v: String, t: Duration) -> laravel::Result<bool> {
        self.probe.add(k, v, t).await
    }
    async fn increment(&self, k: &str, v: i64) -> laravel::Result<Option<i64>> {
        self.probe.increment(k, v).await
    }
    async fn forget(&self, k: &str) -> laravel::Result<bool> {
        self.probe.forget(k).await
    }
    async fn flush(&self) -> laravel::Result<()> {
        self.probe.flush().await
    }
}
fn declining_app() -> laravel::Application {
    super::app_builder()
        .with_config(|c, _| {
            c.cache
                .add_store("declining", StoreConfig::custom("declining"));
            c.set(WalletStorageConfig {
                store: "declining".into(),
                ttl: Some(Duration::from_secs(30)),
            });
        })
        .with_services(|s| {
            s.singleton(async |_| Ok(DecliningStore::default()));
            s.cache().extend("declining", |s, _| async move {
                s.resolve::<DecliningStore>().await
            });
        })
        .create()
}
#[laravel::test(app=declining_app)]
async fn finite_single_preserves_actual_configured_result_false(_app: laravel::Application) {
    let storage = laravel::resolve::<StorageService>().await.unwrap();
    let s = laravel::resolve::<DecliningStore>().await.unwrap();
    assert!(!storage.sync("a", "2.5").await.unwrap());
    assert_eq!(s.single.load(std::sync::atomic::Ordering::SeqCst), 1);
    assert_eq!(storage.get("a").await.unwrap(), "3");
}
#[laravel::test(app=declining_app)]
async fn finite_batch_preserves_actual_configured_result_false(_app: laravel::Application) {
    let storage = laravel::resolve::<StorageService>().await.unwrap();
    let s = laravel::resolve::<DecliningStore>().await.unwrap();
    assert!(
        !storage
            .multi_sync(vec![
                ("a".into(), "2.5".into()),
                ("b".into(), "-8.5".into())
            ])
            .await
            .unwrap()
    );
    assert_eq!(s.batch.load(std::sync::atomic::Ordering::SeqCst), 1);
    assert_eq!(
        storage.multi_get(&["a".into(), "b".into()]).await.unwrap(),
        vec![("a".into(), "3".into()), ("b".into(), "-9".into())]
    );
}
#[laravel::test(app=declining_app)]
async fn flush_preserves_actual_configured_clear_false(_app: laravel::Application) {
    let storage = laravel::resolve::<StorageService>().await.unwrap();
    let s = laravel::resolve::<DecliningStore>().await.unwrap();
    storage.sync("a", 1).await.unwrap();
    assert!(!storage.flush().await.unwrap());
    assert_eq!(s.clear.load(std::sync::atomic::Ordering::SeqCst), 1);
    assert!(storage.get("a").await.is_err());
}
async fn ttl_tables() {
    let c = db::default_connection().unwrap();
    c.schema()
        .create("ttl_cache_values", |t| {
            t.string("key").primary();
            t.medium_text("value");
            t.timestamp("expiration").index();
        })
        .await
        .unwrap();
    c.schema()
        .create("ttl_cache_locks", |t| {
            t.string("key").primary();
            t.string("owner");
            t.timestamp("expiration").index();
        })
        .await
        .unwrap();
}
#[laravel::test(app=database_none)]
async fn database_absent_forget_returns_actual_success_without_changing_sdk_forget(
    _app: laravel::Application,
) {
    ttl_tables().await;
    let storage = laravel::resolve::<StorageService>().await.unwrap();
    let c = laravel::cache::store("ttl_database").unwrap();
    assert!(!c.forget("wallet_sg::missing").await.unwrap());
    assert!(storage.forget("missing").await.unwrap());
    assert!(!c.forget("wallet_sg::missing").await.unwrap());
}
