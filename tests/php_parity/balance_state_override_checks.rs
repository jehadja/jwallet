//! Service selection contracts from AtomicService::blocks and StorageServiceLockDecorator::multiGet.
use crate::support::users::UserFactory;
use jwallet::{
    Error,
    atomic::AtomicService,
    balance_state::{BalanceLease, BalanceLoader, BalanceState, StateService},
    config::WalletLockConfig,
    lock::LockService,
    models::{Wallet, WalletTarget},
    storage::{StorageService, StorageServiceLockDecorator},
};
use std::{
    sync::{Arc, Mutex},
    time::Duration,
};

#[derive(Debug, PartialEq)]
enum Call {
    Fork(Vec<String>),
    Get(String),
    Drop(String, bool),
}

#[derive(Default)]
struct Options {
    value: Option<String>,
    fail_get: bool,
    fail_fork: bool,
    fail_drop: bool,
}

struct Selected {
    calls: Mutex<Vec<Call>>,
    options: Mutex<Options>,
    marker: Error,
    state: StateService,
    locks: Arc<LockService>,
}
#[async_trait::async_trait]
impl BalanceState for Selected {
    fn fork(&self, keys: &[String], load: BalanceLoader) -> Result<Box<dyn BalanceLease>, Error> {
        assert!(keys.iter().all(|key| self.locks.is_blocked(key)));
        self.calls.lock().unwrap().push(Call::Fork(keys.to_vec()));
        if self.options.lock().unwrap().fail_fork {
            return Err(self.marker.clone());
        }
        Ok(Box::new(self.state.fork(keys.to_vec(), load)))
    }
    async fn get(&self, key: &str) -> Result<Option<String>, Error> {
        self.calls.lock().unwrap().push(Call::Get(key.to_owned()));
        {
            let options = self.options.lock().unwrap();
            if options.fail_get {
                return Err(self.marker.clone());
            }
            if options.value.as_deref() == Some(key) {
                return Ok(Some("77".into()));
            }
        }
        self.state.get(key).await
    }
    fn drop_key(&self, key: &str, lease: Option<&dyn BalanceLease>) -> Result<(), Error> {
        self.calls
            .lock()
            .unwrap()
            .push(Call::Drop(key.to_owned(), lease.is_some()));
        if self.options.lock().unwrap().fail_drop {
            return Err(self.marker.clone());
        }
        if let Some(lease) = lease {
            lease.release(key)?;
        }
        Ok(())
    }
}
fn configured(ttl: Duration) -> laravel::Application {
    crate::support::app_builder()
        .with_config(move |c, _| {
            c.set(WalletLockConfig {
                store: "memory".into(),
                ttl,
            });
        })
        .with_services(|s| {
            s.singleton(async |app| {
                Ok(Selected {
                    calls: Mutex::default(),
                    options: Mutex::default(),
                    marker: Error::runtime("selected balance state error"),
                    state: StateService::new(),
                    locks: app.resolve::<LockService>().await?,
                })
            });
            s.singleton_as(async |app| {
                Ok(app.resolve::<Selected>().await? as Arc<dyn BalanceState>)
            });
        })
        .create()
}
fn app() -> laravel::Application {
    configured(Duration::from_secs(30))
}
fn zero() -> laravel::Application {
    configured(Duration::ZERO)
}

async fn funded() -> Arc<Wallet> {
    let wallet = UserFactory::create().await.unwrap().wallet().await.unwrap();
    wallet.deposit(10, None, true).await.unwrap();
    wallet
}
async fn selected() -> Arc<Selected> {
    let selected = laravel::resolve::<Selected>().await.unwrap();
    selected.calls.lock().unwrap().clear();
    selected.into()
}

#[laravel::test(app=app)]
async fn selected_get_precedes_fallback_and_propagates_errors(_app: laravel::Application) {
    let wallet = funded().await;
    let key = wallet.uuid();
    let selected = selected().await;
    selected.options.lock().unwrap().value = Some(key.clone());
    let base = laravel::resolve::<StorageService>().await.unwrap();
    let decorated = laravel::resolve::<StorageServiceLockDecorator>()
        .await
        .unwrap();
    base.sync("other", 12).await.unwrap();
    assert_eq!(
        decorated
            .multi_get(&[key.clone(), "other".into()])
            .await
            .unwrap(),
        [(key.clone(), "77".into()), ("other".into(), "12".into())]
    );
    assert_eq!(
        *selected.calls.lock().unwrap(),
        [Call::Get(key.clone()), Call::Get("other".into())]
    );
    assert_eq!(base.get(&key).await.unwrap(), "10");
    assert_eq!(
        jwallet::persistence::read_balance(&wallet).await.unwrap(),
        "10"
    );
    base.forget(&key).await.unwrap();
    assert_eq!(decorated.get(&key).await.unwrap(), "77");
    selected.options.lock().unwrap().fail_get = true;
    assert!(
        decorated
            .get(&key)
            .await
            .unwrap_err()
            .same_instance(&selected.marker)
    );
}

#[laravel::test(app=app)]
async fn fork_failure_keeps_first_seen_order_and_prevents_writes(_app: laravel::Application) {
    let mut a = funded().await;
    let mut b = funded().await;
    if a.uuid() < b.uuid() {
        std::mem::swap(&mut a, &mut b);
    }
    let selected = selected().await;
    selected.options.lock().unwrap().fail_fork = true;
    let mut called = false;
    let result = laravel::resolve::<AtomicService>()
        .await
        .unwrap()
        .blocks(
            vec![
                WalletTarget::Wallet(&a),
                WalletTarget::Wallet(&b),
                WalletTarget::Wallet(&a),
            ],
            async || {
                called = true;
                a.deposit(4, None, true).await?;
                Ok(true)
            },
        )
        .await;
    assert!(!called);
    assert!(result.unwrap_err().same_instance(&selected.marker));
    assert_eq!(
        *selected.calls.lock().unwrap(),
        [
            Call::Fork(vec![a.uuid(), b.uuid()]),
            Call::Drop(a.uuid(), false),
            Call::Drop(b.uuid(), false)
        ]
    );
    assert!(!selected.locks.is_blocked(&a.uuid()));
    assert!(!selected.locks.is_blocked(&b.uuid()));
    assert_eq!(jwallet::persistence::read_balance(&a).await.unwrap(), "10");
    assert_eq!(
        a.wallet_transactions()
            .await
            .unwrap()
            .count()
            .await
            .unwrap(),
        1
    );
}

#[laravel::test(app=app)]
async fn drop_error_follows_commit_and_releases_the_overlay(_app: laravel::Application) {
    let wallet = funded().await;
    let selected = selected().await;
    selected.options.lock().unwrap().fail_drop = true;
    let result = laravel::resolve::<AtomicService>()
        .await
        .unwrap()
        .block(WalletTarget::Wallet(&wallet), async || {
            wallet.deposit(2, None, true).await?;
            Ok(true)
        })
        .await;
    let error = result.unwrap_err();
    assert!(error.same_instance(&selected.marker));
    assert!(error.sql_commit_acknowledged());
    assert_eq!(
        selected.calls.lock().unwrap().last(),
        Some(&Call::Drop(wallet.uuid(), true))
    );
    assert_eq!(selected.state.get(&wallet.uuid()).await.unwrap(), None);
    assert_eq!(
        jwallet::persistence::read_balance(&wallet).await.unwrap(),
        "12"
    );
    assert_eq!(
        wallet
            .wallet_transactions()
            .await
            .unwrap()
            .count()
            .await
            .unwrap(),
        2
    );
}

#[laravel::test(app=zero)]
async fn failed_lock_still_drops_without_a_fork(_app: laravel::Application) {
    let wallet = UserFactory::create().await.unwrap().wallet().await.unwrap();
    let selected = selected().await;
    let key = wallet.uuid();
    let cache = laravel::cache::store("memory").unwrap();
    let held = cache.lock_until_release(&format!("wallet_lock::{key}"));
    assert!(held.acquire().await.unwrap());
    let mut called = false;
    let result = laravel::resolve::<AtomicService>()
        .await
        .unwrap()
        .block(WalletTarget::Wallet(&wallet), async || {
            called = true;
            Ok(true)
        })
        .await;
    assert!(held.release().await.unwrap());
    assert!(result.is_err());
    assert!(!called);
    assert_eq!(*selected.calls.lock().unwrap(), [Call::Drop(key, false)]);
}

#[tokio::test]
async fn stale_loader_cannot_overwrite_an_owned_replacement() {
    let state = StateService::new();
    let (send, ready) = tokio::sync::oneshot::channel();
    let (finish, wait) = tokio::sync::oneshot::channel();
    let _scope = state.fork(vec!["a".into()], move || async move {
        send.send(()).unwrap();
        wait.await.unwrap();
        Ok(vec![("a".into(), "stale".into())])
    });
    let mut loading = Box::pin(state.get("a"));
    tokio::select! { _=&mut loading=>panic!("unexpected completion"),_=ready=>() }
    let _replacement = state.fork(vec!["a".into()], || async {
        Ok(vec![("a".into(), "new".into())])
    });
    assert_eq!(state.get("a").await.unwrap().as_deref(), Some("new"));
    finish.send(()).unwrap();
    let result = loading.await;
    assert_eq!(state.get("a").await.unwrap().as_deref(), Some("new"));
    assert_eq!(result.unwrap_err().kind(), jwallet::ErrorKind::Runtime);
}

#[tokio::test]
async fn extra_loader_results_do_not_outlive_their_guard() {
    let state = StateService::new();
    let scope = state.fork(vec!["a".into()], || async {
        Ok(vec![("extra".into(), "11".into())])
    });
    assert_eq!(state.get("a").await.unwrap(), None);
    assert_eq!(state.get("extra").await.unwrap().as_deref(), Some("11"));
    drop(scope);
    assert_eq!(state.get("extra").await.unwrap(), None);
}

#[laravel::test(app=app)]
async fn successful_atomic_scope_drops_unique_participants_in_input_order(
    _app: laravel::Application,
) {
    let mut a = funded().await;
    let mut b = funded().await;
    if a.uuid() < b.uuid() {
        std::mem::swap(&mut a, &mut b);
    }
    let selected = selected().await;
    let atomic = laravel::resolve::<AtomicService>().await.unwrap();
    let value = atomic
        .blocks(
            vec![
                WalletTarget::Wallet(&a),
                WalletTarget::Wallet(&b),
                WalletTarget::Wallet(&a),
            ],
            async || {
                atomic
                    .block(WalletTarget::Wallet(&b), async || Ok(true))
                    .await
            },
        )
        .await
        .unwrap();
    assert!(value);
    assert_eq!(
        *selected.calls.lock().unwrap(),
        [
            Call::Fork(vec![a.uuid(), b.uuid()]),
            Call::Drop(a.uuid(), true),
            Call::Drop(b.uuid(), true)
        ]
    );
}

#[laravel::test(app=app)]
async fn cancellation_drops_the_active_overlay_without_touching_sql(_app: laravel::Application) {
    let wallet = funded().await;
    let selected = selected().await;
    let (send, ready) = tokio::sync::oneshot::channel();
    let atomic = laravel::resolve::<AtomicService>().await.unwrap();
    let mut operation = Box::pin(atomic.block(WalletTarget::Wallet(&wallet), async || {
        let balance = selected.state.get(&wallet.uuid()).await?;
        send.send(balance).unwrap();
        std::future::pending::<Result<bool, Error>>().await
    }));
    tokio::select! { _=&mut operation=>panic!("unexpected completion"),value=ready=>assert_eq!(value.unwrap().as_deref(), Some("10")) }
    drop(operation);
    assert_eq!(selected.state.get(&wallet.uuid()).await.unwrap(), None);
    assert_eq!(
        jwallet::persistence::read_balance(&wallet).await.unwrap(),
        "10"
    );
}

#[laravel::test(app=app)]
async fn drop_error_after_false_result_does_not_claim_a_commit(_app: laravel::Application) {
    let wallet = funded().await;
    let selected = selected().await;
    selected.options.lock().unwrap().fail_drop = true;
    let error = laravel::resolve::<AtomicService>()
        .await
        .unwrap()
        .block(WalletTarget::Wallet(&wallet), async || {
            wallet.deposit(2, None, true).await?;
            Ok(false)
        })
        .await
        .unwrap_err();
    assert!(error.same_instance(&selected.marker));
    assert!(!error.sql_commit_acknowledged());
    assert_eq!(
        jwallet::persistence::read_balance(&wallet).await.unwrap(),
        "10"
    );
    assert_eq!(
        wallet
            .wallet_transactions()
            .await
            .unwrap()
            .count()
            .await
            .unwrap(),
        1
    );
}
