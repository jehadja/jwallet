//! Provider-selected pending storage participates in actual wallet operations.
use crate::support::users::UserFactory;
use jwallet::{
    Error, ErrorKind, NumberInput,
    regulator::scratch::{RegulatorScratch, ScratchContext},
};
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, Ordering},
};
struct Selected {
    fail_get: AtomicBool,
    fail_increase: AtomicBool,
    calls: Mutex<Vec<NumberInput>>,
    synced: Mutex<Vec<NumberInput>>,
    fail_forget: AtomicBool,
    cleanup: Mutex<Vec<&'static str>>,
    marker: Error,
}
impl Default for Selected {
    fn default() -> Self {
        Self {
            fail_get: AtomicBool::new(false),
            fail_increase: AtomicBool::new(false),
            calls: Mutex::new(Vec::new()),
            synced: Mutex::new(Vec::new()),
            fail_forget: AtomicBool::new(false),
            cleanup: Mutex::new(Vec::new()),
            marker: Error::runtime("actual provider scratch failure"),
        }
    }
}
impl RegulatorScratch for Selected {
    fn get(&self, context: &ScratchContext) -> Result<String, Error> {
        if self.fail_get.load(Ordering::SeqCst) {
            return Err(self.marker.clone());
        }
        context.default_get()
    }
    fn increase(&self, context: &ScratchContext, value: NumberInput) -> Result<String, Error> {
        self.calls.lock().unwrap().push(value.clone());
        if self.fail_increase.load(Ordering::SeqCst) {
            return Err(self.marker.clone());
        }
        context.default_increase(value)
    }
    fn sync(&self, context: &ScratchContext, value: NumberInput) -> Result<bool, Error> {
        self.synced.lock().unwrap().push(value.clone());
        context.default_sync(value)
    }
    fn forget(&self, context: &ScratchContext) -> Result<bool, Error> {
        self.cleanup.lock().unwrap().push("scratch.forget");
        if self.fail_forget.load(Ordering::SeqCst) {
            return Err(self.marker.clone());
        }
        context.default_forget()
    }
}
#[async_trait::async_trait]
impl jwallet::events::BufferedEventDispatcher for Selected {
    async fn forgot(&self, context: &jwallet::events::DispatchContext) -> Result<(), Error> {
        self.cleanup.lock().unwrap().push("dispatcher.forgot");
        context.default_forgot().await
    }
}
fn app() -> laravel::Application {
    crate::support::app_builder()
        .with_services(|s| {
            s.instance(Selected::default());
            s.singleton_as(async |app| {
                Ok(app.resolve::<Selected>().await? as Arc<dyn RegulatorScratch>)
            });
            s.singleton_as(async |app| {
                Ok(app.resolve::<Selected>().await?
                    as Arc<dyn jwallet::events::BufferedEventDispatcher>)
            });
        })
        .create()
}
async fn funded() -> Arc<jwallet::models::Wallet> {
    let user = UserFactory::create().await.unwrap();
    let wallet = user.wallet().await.unwrap();
    wallet.deposit(100, None, true).await.unwrap();
    laravel::resolve::<Selected>()
        .await
        .unwrap()
        .calls
        .lock()
        .unwrap()
        .clear();
    laravel::resolve::<Selected>()
        .await
        .unwrap()
        .cleanup
        .lock()
        .unwrap()
        .clear();
    laravel::resolve::<Selected>()
        .await
        .unwrap()
        .synced
        .lock()
        .unwrap()
        .clear();
    wallet
}
#[laravel::test(app=app)]
async fn provider_selected_storage_receives_actual_deposit_increment(_app: laravel::Application) {
    let wallet = funded().await;
    wallet.deposit(10, None, true).await.unwrap();
    assert_eq!(
        jwallet::persistence::read_balance(&wallet).await.unwrap(),
        "110"
    );
    assert_eq!(wallet.balance().await.unwrap(), "110");
    let selected = laravel::resolve::<Selected>().await.unwrap();
    assert_eq!(
        // Pinned AssistantService::getSums adds at scale 64. Only the missing-key
        // fallback rounds to minor units. See DepositScratchTest.php.
        *selected.calls.lock().unwrap(),
        vec![NumberInput::Text(format!("10.{}", "0".repeat(64)))]
    );
    assert_eq!(
        *selected.synced.lock().unwrap(),
        vec![NumberInput::from("10")]
    );
}
#[laravel::test(app=app)]
async fn selected_increment_error_rolls_back_the_actual_ledger_and_preserves_cause(
    _app: laravel::Application,
) {
    let wallet = funded().await;
    let selected = laravel::resolve::<Selected>().await.unwrap();
    selected.fail_increase.store(true, Ordering::SeqCst);
    let error = match wallet.deposit(10, None, true).await {
        Err(error) => error,
        Ok(_) => panic!("configured increment error ignored"),
    };
    assert_eq!(error.kind(), ErrorKind::TransactionFailed);
    assert!(error.previous().unwrap().same_instance(&selected.marker));
    assert!(!error.sql_commit_acknowledged());
    assert_eq!(
        jwallet::persistence::read_balance(&wallet).await.unwrap(),
        "100"
    );
    assert_eq!(wallet.balance().await.unwrap(), "100");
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
#[laravel::test(app=app)]
async fn selected_get_error_reaches_public_balance_without_a_panic_or_default_zero(
    _app: laravel::Application,
) {
    let wallet = funded().await;
    let selected = laravel::resolve::<Selected>().await.unwrap();
    selected.fail_get.store(true, Ordering::SeqCst);
    assert!(
        wallet
            .balance()
            .await
            .unwrap_err()
            .same_instance(&selected.marker)
    );
    assert_eq!(
        jwallet::persistence::read_balance(&wallet).await.unwrap(),
        "100"
    );
}

#[laravel::test(app=app)]
async fn successful_native_commit_forgets_scratch_before_the_selected_dispatcher(
    _app: laravel::Application,
) {
    let wallet = funded().await;
    wallet.deposit(10, None, true).await.unwrap();
    assert_eq!(
        jwallet::persistence::read_balance(&wallet).await.unwrap(),
        "110"
    );
    let selected = laravel::resolve::<Selected>().await.unwrap();
    assert_eq!(
        *selected.cleanup.lock().unwrap(),
        ["scratch.forget", "dispatcher.forgot"]
    );
}

#[laravel::test(app=app)]
async fn failure_forgetting_committed_scratch_preserves_money_and_still_clears_events(
    _app: laravel::Application,
) {
    let wallet = funded().await;
    let selected = laravel::resolve::<Selected>().await.unwrap();
    selected.fail_forget.store(true, Ordering::SeqCst);
    let Err(error) = wallet.deposit(10, None, true).await else {
        panic!("post-commit cleanup failure was hidden");
    };
    assert_eq!(error.kind(), ErrorKind::TransactionFailed);
    assert!(error.previous().unwrap().same_instance(&selected.marker));
    assert!(error.sql_commit_acknowledged());
    assert_eq!(
        *selected.cleanup.lock().unwrap(),
        ["scratch.forget", "dispatcher.forgot"]
    );
    assert_eq!(
        jwallet::persistence::read_balance(&wallet).await.unwrap(),
        "110"
    );
    assert_eq!(wallet.balance().await.unwrap(), "110");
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
    selected.fail_forget.store(false, Ordering::SeqCst);
    wallet.deposit(1, None, true).await.unwrap();
    assert_eq!(
        jwallet::persistence::read_balance(&wallet).await.unwrap(),
        "111"
    );
}

struct NoRows;

#[async_trait::async_trait]
impl jwallet::repository::WalletBalanceRepository for NoRows {
    async fn update_balances(
        &self,
        _values: Vec<(i64, NumberInput)>,
        _columns: Vec<(i64, jwallet::records::Attributes)>,
    ) -> Result<u64, Error> {
        Ok(0)
    }
}
fn missing_projection_app() -> laravel::Application {
    crate::support::app_builder()
        .with_services(|s| {
            s.singleton_as(async |_| {
                Ok(Arc::new(NoRows) as Arc<dyn jwallet::repository::WalletBalanceRepository>)
            });
        })
        .create()
}

#[laravel::test(app=missing_projection_app)]
async fn missing_balance_update_aborts_ledger_and_cache_in_the_same_transaction(
    _app: laravel::Application,
) {
    let user = UserFactory::create().await.unwrap();
    let wallet = user.wallet().await.unwrap();
    wallet.save_or_fail().await.unwrap();
    let result = wallet.deposit(10, None, true).await;
    assert_eq!(
        wallet
            .wallet_transactions()
            .await
            .unwrap()
            .count()
            .await
            .unwrap(),
        0
    );
    assert!(result.is_err());
    assert_eq!(
        jwallet::persistence::read_balance(&wallet).await.unwrap(),
        "0"
    );
    assert_eq!(wallet.balance().await.unwrap(), "0");
}
