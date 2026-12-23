//! Commit-time balance projection inside an owned Jwallet database transaction.
//! Native SDK-only outer transaction hooks are a separate integration boundary.
//! A::Json is the Rust JSON-column representation of a PHP JSON-text projection;
//! this does not assert that PHP projectors accept array-valued column bindings.
use crate::support::users::UserFactory;
use jwallet::{
    Error, ErrorKind,
    bookkeeper::BookkeeperService,
    database::DatabaseService,
    models::Wallet,
    projector::WalletBatchProjector,
    records::{AttributeValue as A, Attributes},
    state::WalletKey,
};
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, Ordering},
};

fn key(wallet: &Wallet) -> i64 {
    match wallet.key() {
        Some(WalletKey::Integer(id)) => id,
        other => panic!("expected an actual persisted wallet key, got {other:?}"),
    }
}

#[derive(laravel::db::FromRow)]
struct WalletSql {
    balance: String,
    meta: Option<serde_json::Value>,
}
async fn sql_wallet(id: i64) -> Result<WalletSql, Error> {
    let tables = jwallet::persistence::tables();
    Ok(laravel::db::table(tables.physical(&tables.wallet))
        .filter(laravel::db::col("id").eq(id))
        .get::<WalletSql>()
        .await
        .map_err(Error::from_framework_transport)?
        .into_iter()
        .next()
        .expect("the prepared wallet is an actual SQL row"))
}
async fn ledger_count() -> Result<u64, Error> {
    let tables = jwallet::persistence::tables();
    laravel::db::table(tables.physical(&tables.transaction))
        .count()
        .await
        .map_err(Error::from_framework_transport)
}

#[derive(Clone, Debug)]
struct ProjectionCall {
    balances: Vec<(i64, String)>,
    wallet_keys: Vec<i64>,
    in_transaction: bool,
    ledger_rows: u64,
    raw_balances: Vec<(i64, String)>,
}
struct RecordingProjector {
    calls: Mutex<Vec<ProjectionCall>>,
    reject: AtomicBool,
    failure: Error,
    balance_override: Mutex<Option<String>>,
    balance_events: Mutex<Vec<(i64, String)>>,
}
impl Default for RecordingProjector {
    fn default() -> Self {
        Self {
            calls: Mutex::new(vec![]),
            reject: AtomicBool::new(false),
            failure: Error::runtime("actual configured projector failure"),
            balance_override: Mutex::new(None),
            balance_events: Mutex::new(vec![]),
        }
    }
}
#[async_trait::async_trait]
impl WalletBatchProjector for RecordingProjector {
    async fn project(
        &self,
        balances: &[(i64, String)],
        wallets: &[(i64, Arc<Wallet>)],
    ) -> Result<Vec<(i64, Attributes)>, Error> {
        let mut raw_balances = vec![];
        for (id, _) in balances {
            raw_balances.push((*id, sql_wallet(*id).await?.balance));
        }
        let call = ProjectionCall {
            balances: balances.to_vec(),
            wallet_keys: wallets
                .iter()
                .map(|(id, wallet)| {
                    assert_eq!(*id, key(wallet));
                    *id
                })
                .collect(),
            in_transaction: laravel::db::default_connection()
                .map_err(Error::from_framework_transport)?
                .in_transaction(),
            ledger_rows: ledger_count().await?,
            raw_balances,
        };
        self.calls.lock().unwrap().push(call);
        if self.reject.load(Ordering::SeqCst) {
            return Err(self.failure.clone());
        }
        let override_balance = self.balance_override.lock().unwrap().clone();
        Ok(balances
            .iter()
            .map(|(id, balance)| {
                let mut columns = vec![(
                    "meta".into(),
                    A::Json(serde_json::json!({
                        "projected": true, "committed_balance": balance,
                    })),
                )];
                if let Some(value) = &override_balance {
                    columns.push(("balance".into(), A::Text(value.clone())));
                }
                (*id, columns)
            })
            .collect())
    }
}
fn projected_app() -> laravel::Application {
    let projector = Arc::new(RecordingProjector::default());
    let service = projector.clone();
    crate::support::app_builder()
        .with_services(move |services| {
            let service = service.clone();
            services.singleton_as(move |_| {
                let service = service.clone();
                async move { Ok(service) }
            });
            services.singleton_as(async |app| {
                Ok(app.resolve::<RecordingProjector>().await? as Arc<dyn WalletBatchProjector>)
            });
        })
        .with_events(move |events, _| {
            let projector = projector.clone();
            events.listen_at_dispatch(
                move |event: laravel::event::Event<jwallet::events::BalanceUpdatedEvent>| {
                    let projector = projector.clone();
                    async move {
                        projector
                            .balance_events
                            .lock()
                            .unwrap()
                            .push((event.wallet_id, event.balance.clone()));
                        Ok::<(), laravel::Error>(())
                    }
                },
            );
        })
        .create()
}

#[laravel::test(app = projected_app)]
async fn outer_commit_coalesces_two_movements_and_projects_columns_in_the_same_sql_transaction(
    _app: laravel::Application,
) {
    let user = UserFactory::create().await.unwrap();
    let wallet = user.wallet().await.unwrap();
    wallet.save_or_fail().await.unwrap();
    let id = key(&wallet);
    assert_eq!(sql_wallet(id).await.unwrap().balance, "0");
    assert_eq!(ledger_count().await.unwrap(), 0);
    let projector = laravel::resolve::<RecordingProjector>().await.unwrap();
    assert!(projector.calls.lock().unwrap().is_empty());
    let database = laravel::resolve::<DatabaseService>().await.unwrap();
    assert!(
        database
            .transaction(async || {
                user.deposit(10).await?;
                assert_eq!(user.balance_int().await?, 10);
                assert_eq!(
                    sql_wallet(id).await?.balance,
                    "0",
                    "raw SQL balance waits for outer commit"
                );
                assert!(projector.calls.lock().unwrap().is_empty());
                user.deposit(20).await?;
                assert_eq!(user.balance_int().await?, 30);
                assert_eq!(sql_wallet(id).await?.balance, "0");
                assert_eq!(ledger_count().await?, 2);
                assert!(projector.calls.lock().unwrap().is_empty());
                Ok(true)
            })
            .await
            .unwrap()
    );
    let calls = projector.calls.lock().unwrap().clone();
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].balances, vec![(id, "30".into())]);
    assert_eq!(calls[0].wallet_keys, vec![id]);
    assert!(calls[0].in_transaction);
    assert_eq!(calls[0].ledger_rows, 2);
    assert_eq!(calls[0].raw_balances, vec![(id, "0".into())]);
    let row = sql_wallet(id).await.unwrap();
    assert_eq!(row.balance, "30");
    assert_eq!(
        row.meta,
        Some(serde_json::json!({"projected":true,"committed_balance":"30"}))
    );
    assert_eq!(user.balance_int().await.unwrap(), 30);
    assert_eq!(
        laravel::resolve::<BookkeeperService>()
            .await
            .unwrap()
            .amount(&wallet)
            .await
            .unwrap(),
        "30"
    );
}

#[laravel::test(app = projected_app)]
async fn net_zero_outer_batch_keeps_ledger_but_does_not_invoke_the_projector(
    _app: laravel::Application,
) {
    let user = UserFactory::create().await.unwrap();
    let wallet = user.wallet().await.unwrap();
    wallet.save_or_fail().await.unwrap();
    let id = key(&wallet);
    let old = sql_wallet(id).await.unwrap();
    assert_eq!(old.balance, "0");
    let projector = laravel::resolve::<RecordingProjector>().await.unwrap();
    let database = laravel::resolve::<DatabaseService>().await.unwrap();
    assert!(
        database
            .transaction(async || {
                user.deposit(10).await?;
                user.withdraw(10).await?;
                assert_eq!(user.balance_int().await?, 0);
                assert!(projector.calls.lock().unwrap().is_empty());
                Ok(true)
            })
            .await
            .unwrap()
    );
    assert!(projector.calls.lock().unwrap().is_empty());
    assert_eq!(ledger_count().await.unwrap(), 2);
    let after = sql_wallet(id).await.unwrap();
    assert_eq!(after.balance, "0");
    assert_eq!(after.meta, old.meta);
}

#[laravel::test(app = projected_app)]
async fn projector_throw_is_wrapped_with_actual_cause_and_rolls_back_all_money_writes(
    _app: laravel::Application,
) {
    let user = UserFactory::create().await.unwrap();
    let wallet = user.wallet().await.unwrap();
    wallet.save_or_fail().await.unwrap();
    let id = key(&wallet);
    let old = sql_wallet(id).await.unwrap();
    assert_eq!(old.balance, "0");
    let projector = laravel::resolve::<RecordingProjector>().await.unwrap();
    projector.reject.store(true, Ordering::SeqCst);
    let expected = projector.failure.clone();
    let database = laravel::resolve::<DatabaseService>().await.unwrap();
    let result = database
        .transaction(async || {
            user.deposit(10).await?;
            user.deposit(20).await?;
            assert_eq!(user.balance_int().await?, 30);
            assert_eq!(ledger_count().await?, 2);
            Ok(true)
        })
        .await;
    let error = result.expect_err("the configured pre-commit projector must actually run");
    assert_eq!(error.kind(), ErrorKind::TransactionFailed);
    assert_eq!(error.code(), "1024");
    assert!(error.previous().unwrap().same_instance(&expected));
    assert_eq!(projector.calls.lock().unwrap().len(), 1);
    assert_eq!(ledger_count().await.unwrap(), 0);
    let after = sql_wallet(id).await.unwrap();
    assert_eq!(after.balance, "0");
    assert_eq!(after.meta, old.meta);
    assert_eq!(user.balance_int().await.unwrap(), 0);
    assert_eq!(
        laravel::resolve::<BookkeeperService>()
            .await
            .unwrap()
            .amount(&wallet)
            .await
            .unwrap(),
        "0"
    );
}

#[laravel::test(app = projected_app)]
async fn projected_sql_balance_does_not_replace_computed_cache_model_or_event_balance(
    _app: laravel::Application,
) {
    let user = UserFactory::create().await.unwrap();
    let wallet = user.wallet().await.unwrap();
    wallet.save_or_fail().await.unwrap();
    let id = key(&wallet);
    let projector = laravel::resolve::<RecordingProjector>().await.unwrap();
    *projector.balance_override.lock().unwrap() = Some("700".into());
    let database = laravel::resolve::<DatabaseService>().await.unwrap();
    assert!(
        database
            .transaction(async || {
                user.deposit(10).await?;
                user.deposit(20).await?;
                Ok(true)
            })
            .await
            .unwrap()
    );
    assert_eq!(sql_wallet(id).await.unwrap().balance, "700");
    assert_eq!(user.balance_int().await.unwrap(), 30);
    assert_eq!(
        wallet.raw_original_balance(),
        jwallet::NumberInput::Text("30".into())
    );
    assert_eq!(
        laravel::resolve::<BookkeeperService>()
            .await
            .unwrap()
            .amount(&wallet)
            .await
            .unwrap(),
        "30"
    );
    assert_eq!(
        *projector.balance_events.lock().unwrap(),
        vec![(id, "30".into())]
    );
    let calls = projector.calls.lock().unwrap().clone();
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].balances, vec![(id, "30".into())]);
    assert_eq!(ledger_count().await.unwrap(), 2);
}

#[laravel::test(app = projected_app)]
async fn direct_deposit_projector_failure_rolls_back_before_any_balance_event(
    _app: laravel::Application,
) {
    let user = UserFactory::create().await.unwrap();
    let wallet = user.wallet().await.unwrap();
    wallet.save_or_fail().await.unwrap();
    let id = key(&wallet);
    let projector = laravel::resolve::<RecordingProjector>().await.unwrap();
    projector.reject.store(true, Ordering::SeqCst);
    let expected = projector.failure.clone();
    let error = match user.deposit(10).await {
        Err(error) => error,
        Ok(_) => panic!("a direct deposit must run its pre-commit projector"),
    };
    assert_eq!(error.kind(), ErrorKind::TransactionFailed);
    assert_eq!(error.code(), "1024");
    assert!(error.previous().unwrap().same_instance(&expected));
    let calls = projector.calls.lock().unwrap().clone();
    assert_eq!(calls.len(), 1);
    assert!(calls[0].in_transaction);
    assert_eq!(calls[0].ledger_rows, 1);
    assert_eq!(calls[0].raw_balances, vec![(id, "0".into())]);
    assert_eq!(ledger_count().await.unwrap(), 0);
    assert_eq!(sql_wallet(id).await.unwrap().balance, "0");
    assert_eq!(user.balance_int().await.unwrap(), 0);
    assert_eq!(
        laravel::resolve::<BookkeeperService>()
            .await
            .unwrap()
            .amount(&wallet)
            .await
            .unwrap(),
        "0"
    );
    assert!(projector.balance_events.lock().unwrap().is_empty());
}

#[laravel::test(app = projected_app)]
async fn cancelled_owned_transaction_cleans_up_before_a_subsequent_movement(
    _app: laravel::Application,
) {
    let user = Arc::new(UserFactory::create().await.unwrap());
    let wallet = user.wallet().await.unwrap();
    wallet.save_or_fail().await.unwrap();
    let id = key(&wallet);
    let original_before = wallet.raw_original_balance();
    let projector = laravel::resolve::<RecordingProjector>().await.unwrap();
    let database: Arc<DatabaseService> =
        laravel::resolve::<DatabaseService>().await.unwrap().into();
    let entered = Arc::new(tokio::sync::Notify::new());
    let handle = {
        let user = user.clone();
        let entered = entered.clone();
        laravel::task::spawn(async move {
            database
                .transaction(async || {
                    user.deposit(10).await?;
                    assert_eq!(user.balance_int().await?, 10);
                    entered.notify_one();
                    std::future::pending::<()>().await;
                    Ok(true)
                })
                .await
        })
    };
    tokio::time::timeout(std::time::Duration::from_secs(3), entered.notified())
        .await
        .expect("the real callback reaches its post-deposit suspension");
    assert!(projector.calls.lock().unwrap().is_empty());
    handle.abort();
    assert!(handle.await.unwrap_err().is_cancelled());
    let row = tokio::time::timeout(std::time::Duration::from_secs(3), sql_wallet(id))
        .await
        .expect("the actual connection completes rollback before SQL readback")
        .unwrap();
    assert_eq!(row.balance, "0");
    assert_eq!(ledger_count().await.unwrap(), 0);
    assert_eq!(user.balance_int().await.unwrap(), 0);
    assert_eq!(wallet.raw_original_balance(), original_before);
    assert_eq!(
        laravel::resolve::<BookkeeperService>()
            .await
            .unwrap()
            .amount(&wallet)
            .await
            .unwrap(),
        "0"
    );
    assert!(projector.calls.lock().unwrap().is_empty());
    assert!(projector.balance_events.lock().unwrap().is_empty());
    tokio::time::timeout(std::time::Duration::from_secs(3), user.deposit(7))
        .await
        .expect("the cancelled owner releases the actual wallet lock")
        .unwrap();
    assert_eq!(user.balance_int().await.unwrap(), 7);
    assert_eq!(sql_wallet(id).await.unwrap().balance, "7");
    assert_eq!(ledger_count().await.unwrap(), 1);
    assert_eq!(projector.calls.lock().unwrap().len(), 1);
    assert_eq!(
        *projector.balance_events.lock().unwrap(),
        vec![(id, "7".into())]
    );
}

#[laravel::test(app = projected_app)]
async fn native_child_savepoint_rollback_is_excluded_from_the_owned_outer_projection(
    _app: laravel::Application,
) {
    let user = UserFactory::create().await.unwrap();
    let wallet = user.wallet().await.unwrap();
    wallet.save_or_fail().await.unwrap();
    let id = key(&wallet);
    let projector = laravel::resolve::<RecordingProjector>().await.unwrap();
    let database = laravel::resolve::<DatabaseService>().await.unwrap();
    assert!(
        database
            .transaction(async || {
                user.deposit(20).await?;
                let child: laravel::Result<bool> = laravel::db::transaction(async |_tx| {
                    user.deposit(30).await.map_err(laravel::Error::from)?;
                    assert_eq!(user.balance_int().await.map_err(laravel::Error::from)?, 50);
                    Err(Error::runtime("actual nested savepoint rollback").into())
                })
                .await;
                assert!(child.is_err());
                assert_eq!(user.balance_int().await?, 20);
                user.deposit(10).await?;
                assert_eq!(user.balance_int().await?, 30);
                assert_eq!(sql_wallet(id).await?.balance, "0");
                assert_eq!(ledger_count().await?, 2);
                assert!(projector.calls.lock().unwrap().is_empty());
                Ok(true)
            })
            .await
            .unwrap()
    );
    assert_eq!(sql_wallet(id).await.unwrap().balance, "30");
    assert_eq!(user.balance_int().await.unwrap(), 30);
    assert_eq!(ledger_count().await.unwrap(), 2);
    let calls = projector.calls.lock().unwrap().clone();
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].balances, vec![(id, "30".into())]);
    assert_eq!(calls[0].ledger_rows, 2);
    assert_eq!(
        *projector.balance_events.lock().unwrap(),
        vec![(id, "30".into())]
    );
}

#[laravel::test(app = projected_app)]
async fn owned_refresh_balance_defers_its_repair_sql_and_projects_once_on_commit(
    _app: laravel::Application,
) {
    let user = UserFactory::create().await.unwrap();
    user.deposit(40).await.unwrap();
    let wallet = user.wallet().await.unwrap();
    let id = key(&wallet);
    let tables = jwallet::persistence::tables();
    laravel::db::table(tables.physical(&tables.wallet))
        .filter(laravel::db::col("id").eq(id))
        .update(laravel::db::values! { balance:"5" })
        .await
        .unwrap();
    wallet.refresh().await.unwrap();
    let bookkeeper = laravel::resolve::<BookkeeperService>().await.unwrap();
    bookkeeper.forget(&wallet).await.unwrap();
    assert_eq!(sql_wallet(id).await.unwrap().balance, "5");
    assert_eq!(user.balance_int().await.unwrap(), 5);
    let projector = laravel::resolve::<RecordingProjector>().await.unwrap();
    projector.calls.lock().unwrap().clear();
    projector.balance_events.lock().unwrap().clear();
    let database = laravel::resolve::<DatabaseService>().await.unwrap();
    assert!(
        database
            .transaction(async || {
                assert!(wallet.refresh_balance().await?);
                assert_eq!(user.balance_int().await?, 40);
                assert_eq!(
                    sql_wallet(id).await?.balance,
                    "5",
                    "refreshBalance queues its repair until outer commit"
                );
                assert!(projector.calls.lock().unwrap().is_empty());
                Ok(true)
            })
            .await
            .unwrap()
    );
    assert_eq!(sql_wallet(id).await.unwrap().balance, "40");
    assert_eq!(user.balance_int().await.unwrap(), 40);
    assert_eq!(bookkeeper.amount(&wallet).await.unwrap(), "40");
    let calls = projector.calls.lock().unwrap().clone();
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].balances, vec![(id, "40".into())]);
    assert_eq!(calls[0].raw_balances, vec![(id, "5".into())]);
    assert_eq!(
        *projector.balance_events.lock().unwrap(),
        vec![(id, "40".into())]
    );
}

#[laravel::test(app = projected_app)]
async fn projector_and_balance_events_retain_first_seen_wallet_order_instead_of_key_sort_order(
    _app: laravel::Application,
) {
    let first = UserFactory::create().await.unwrap();
    let second = UserFactory::create().await.unwrap();
    let first_wallet = first.wallet().await.unwrap();
    let second_wallet = second.wallet().await.unwrap();
    first_wallet.save_or_fail().await.unwrap();
    second_wallet.save_or_fail().await.unwrap();
    let first_id = key(&first_wallet);
    let second_id = key(&second_wallet);
    assert!(first_id < second_id);
    let projector = laravel::resolve::<RecordingProjector>().await.unwrap();
    let database = laravel::resolve::<DatabaseService>().await.unwrap();
    assert!(
        database
            .transaction(async || {
                second.deposit(20).await?;
                first.deposit(10).await?;
                assert!(projector.calls.lock().unwrap().is_empty());
                Ok(true)
            })
            .await
            .unwrap()
    );
    let calls = projector.calls.lock().unwrap().clone();
    assert_eq!(calls.len(), 1);
    assert_eq!(
        calls[0].balances,
        vec![(second_id, "20".into()), (first_id, "10".into())]
    );
    assert_eq!(calls[0].wallet_keys, vec![second_id, first_id]);
    assert_eq!(
        calls[0].raw_balances,
        vec![(second_id, "0".into()), (first_id, "0".into())]
    );
    assert_eq!(
        *projector.balance_events.lock().unwrap(),
        vec![(second_id, "20".into()), (first_id, "10".into())]
    );
    assert_eq!(sql_wallet(first_id).await.unwrap().balance, "10");
    assert_eq!(sql_wallet(second_id).await.unwrap().balance, "20");
}

fn long_lease_app() -> laravel::Application {
    crate::support::app_builder()
        .with_services(|services| {
            services.instance(jwallet::config::WalletLockConfig {
                store: "memory".into(),
                ttl: std::time::Duration::from_secs(60),
            });
        })
        .create()
}

#[laravel::test(app = long_lease_app)]
async fn cold_receiver_seed_lock_is_released_after_a_successful_transfer_before_its_ttl(
    _app: laravel::Application,
) {
    let sender = UserFactory::create().await.unwrap();
    sender.deposit(100).await.unwrap();
    let receiver = UserFactory::create().await.unwrap();
    let receiver_wallet = receiver.wallet().await.unwrap();
    receiver_wallet.save_or_fail().await.unwrap();
    let uuid = receiver_wallet.uuid();
    laravel::resolve::<BookkeeperService>()
        .await
        .unwrap()
        .forget(&receiver_wallet)
        .await
        .unwrap();
    let storage = laravel::resolve::<dyn jwallet::storage::StorageOperations>()
        .await
        .unwrap();
    assert_eq!(
        storage
            .get(&uuid)
            .await
            .expect_err("receiver cache is cold")
            .kind(),
        ErrorKind::RecordNotFound
    );
    let config = laravel::resolve::<jwallet::config::WalletLockConfig>()
        .await
        .unwrap();
    assert_eq!(config.ttl, std::time::Duration::from_secs(60));
    let contender = laravel::resolve::<laravel::cache::CacheManager>()
        .await
        .unwrap()
        .store(&config.store)
        .unwrap()
        .lock(&format!("wallet_lock::{uuid}"), config.ttl);
    let database = laravel::resolve::<DatabaseService>().await.unwrap();
    let started = std::time::Instant::now();
    assert!(
        database
            .transaction(async || {
                sender.transfer(&receiver, 30).await?;
                assert_eq!(receiver.balance_int().await?, 30);
                assert!(
                    contender
                        .is_locked()
                        .await
                        .map_err(Error::from_framework_transport)?
                );
                Ok(true)
            })
            .await
            .unwrap()
    );
    assert!(
        started.elapsed() < config.ttl,
        "lease expiry cannot provide this result"
    );
    assert!(
        contender.acquire().await.unwrap(),
        "the cold receiver seed lock must be released at successful commit"
    );
    assert!(contender.release().await.unwrap());
    assert_eq!(sender.balance_int().await.unwrap(), 70);
    assert_eq!(receiver.balance_int().await.unwrap(), 30);
}

#[laravel::test(app = long_lease_app)]
async fn cold_receiver_seed_lock_is_released_after_owned_rollback_before_its_ttl(
    _app: laravel::Application,
) {
    let sender = UserFactory::create().await.unwrap();
    sender.deposit(100).await.unwrap();
    let receiver = UserFactory::create().await.unwrap();
    let receiver_wallet = receiver.wallet().await.unwrap();
    receiver_wallet.save_or_fail().await.unwrap();
    let uuid = receiver_wallet.uuid();
    laravel::resolve::<BookkeeperService>()
        .await
        .unwrap()
        .forget(&receiver_wallet)
        .await
        .unwrap();
    let storage = laravel::resolve::<dyn jwallet::storage::StorageOperations>()
        .await
        .unwrap();
    assert_eq!(
        storage
            .get(&uuid)
            .await
            .expect_err("receiver cache is cold")
            .kind(),
        ErrorKind::RecordNotFound
    );
    let config = laravel::resolve::<jwallet::config::WalletLockConfig>()
        .await
        .unwrap();
    assert_eq!(config.ttl, std::time::Duration::from_secs(60));
    let contender = laravel::resolve::<laravel::cache::CacheManager>()
        .await
        .unwrap()
        .store(&config.store)
        .unwrap()
        .lock(&format!("wallet_lock::{uuid}"), config.ttl);
    let database = laravel::resolve::<DatabaseService>().await.unwrap();
    let expected = Error::runtime("actual transfer rollback");
    let started = std::time::Instant::now();
    let error = database
        .transaction(async || {
            sender.transfer(&receiver, 30).await?;
            assert_eq!(receiver.balance_int().await?, 30);
            assert!(
                contender
                    .is_locked()
                    .await
                    .map_err(Error::from_framework_transport)?
            );
            Err::<bool, _>(expected.clone())
        })
        .await
        .expect_err("the explicit callback failure must roll back");
    assert_eq!(error.kind(), ErrorKind::TransactionFailed);
    assert!(error.previous().unwrap().same_instance(&expected));
    assert!(
        started.elapsed() < config.ttl,
        "lease expiry cannot provide this result"
    );
    assert!(
        contender.acquire().await.unwrap(),
        "the cold receiver seed lock must be released before rollback returns"
    );
    assert!(contender.release().await.unwrap());
    assert_eq!(sender.balance_int().await.unwrap(), 100);
    assert_eq!(receiver.balance_int().await.unwrap(), 0);
    assert_eq!(ledger_count().await.unwrap(), 1);
}

#[derive(Debug)]
struct ChildCommitListenerFailure;
impl std::fmt::Display for ChildCommitListenerFailure {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("actual native child after-commit listener failure")
    }
}
impl std::error::Error for ChildCommitListenerFailure {}
impl jwallet::PackageException for ChildCommitListenerFailure {
    fn identity(&self) -> &'static str {
        "JwalletTest\\ChildCommitListenerFailure"
    }
    fn code(&self) -> &str {
        "91"
    }
}

#[laravel::test(app = projected_app)]
async fn committed_child_listener_error_does_not_restore_cache_for_successful_root_sql(
    _app: laravel::Application,
) {
    let user = UserFactory::create().await.unwrap();
    let wallet = user.wallet().await.unwrap();
    wallet.save_or_fail().await.unwrap();
    let id = key(&wallet);
    let expected = Error::from_package(ChildCommitListenerFailure);
    let database = laravel::resolve::<DatabaseService>().await.unwrap();
    let result = database
        .transaction(async || {
            laravel::db::transaction(async |_child| {
                user.deposit(10).await.map_err(laravel::Error::from)?;
                let cause = expected.clone();
                laravel::db::after_commit(move || async move {
                    Err::<(), laravel::Error>(cause.into_framework())
                })
                .await?;
                Ok(())
            })
            .await
            .map_err(Error::from_framework_transport)?;
            assert_eq!(user.balance_int().await?, 10);
            Ok(true)
        })
        .await;
    let error = result.expect_err("the actual child listener must propagate after SQL commit");
    assert!(error.same_instance(&expected), "actual error: {error:?}");
    assert_eq!(sql_wallet(id).await.unwrap().balance, "10");
    assert_eq!(ledger_count().await.unwrap(), 1);
    assert_eq!(
        laravel::resolve::<BookkeeperService>()
            .await
            .unwrap()
            .amount(&wallet)
            .await
            .unwrap(),
        "10",
        "a listener error cannot undo a successful native SQL commit"
    );
    assert_eq!(user.balance_int().await.unwrap(), 10);
    assert_eq!(
        wallet.raw_original_balance(),
        jwallet::NumberInput::Text("10".into())
    );
    user.deposit(5).await.unwrap();
    assert_eq!(sql_wallet(id).await.unwrap().balance, "15");
    assert_eq!(user.balance_int().await.unwrap(), 15);
    assert_eq!(ledger_count().await.unwrap(), 2);
}

#[laravel::test(app = projected_app)]
async fn mixed_zero_participants_reach_the_projector_without_zero_balance_events(
    _app: laravel::Application,
) {
    let first = UserFactory::create().await.unwrap();
    let second = UserFactory::create().await.unwrap();
    let first_wallet = first.wallet().await.unwrap();
    let second_wallet = second.wallet().await.unwrap();
    first_wallet.save_or_fail().await.unwrap();
    second_wallet.save_or_fail().await.unwrap();
    let first_id = key(&first_wallet);
    let second_id = key(&second_wallet);
    let projector = laravel::resolve::<RecordingProjector>().await.unwrap();
    let database = laravel::resolve::<DatabaseService>().await.unwrap();
    assert!(
        database
            .transaction(async || {
                first.deposit(10).await?;
                second.deposit(0).await?;
                second.deposit_with_options(50, None, false).await?;
                assert_eq!(first.balance_int().await?, 10);
                assert_eq!(second.balance_int().await?, 0);
                assert!(projector.calls.lock().unwrap().is_empty());
                Ok(true)
            })
            .await
            .unwrap()
    );
    let calls = projector.calls.lock().unwrap().clone();
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].balances, vec![(first_id, "10".into())]);
    assert_eq!(calls[0].wallet_keys, vec![first_id, second_id]);
    assert_eq!(calls[0].ledger_rows, 3);
    assert_eq!(sql_wallet(first_id).await.unwrap().balance, "10");
    assert_eq!(sql_wallet(second_id).await.unwrap().balance, "0");
    assert_eq!(
        *projector.balance_events.lock().unwrap(),
        vec![(first_id, "10".into())]
    );
}
