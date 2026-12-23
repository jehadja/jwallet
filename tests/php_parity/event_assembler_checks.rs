//! UNREGISTERED / UNEXECUTED source draft. Proposed traits/AssembledEvent first
//! need an operational default binding; missing APIs/imports are never red credit.
//! PHP: event assemblers consume actual models; Regulator.committed always flushes
//! queued events in finally even when balance assembly itself throws.
use crate::support::users::UserFactory;
use jwallet::{
    Error, ErrorKind,
    events::{
        AssembledEvent, BalanceUpdatedEventAssembler, TransactionCreatedEventAssembler,
        WalletCreatedEventAssembler,
    },
    models::{Transaction, Wallet},
    records::AttributeValue,
    state::WalletKey,
};
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, Ordering},
};
#[derive(Clone, Debug)]
struct Payload {
    role: &'static str,
    id: i64,
    wallet: i64,
    amount: Option<String>,
    uuid: String,
    state_ptr: usize,
    marker: Arc<()>,
}
struct CustomWallet(Payload);
struct CustomTransaction(Payload);
struct CustomBalance(Payload);
struct SharedWalletBalance(Payload);
#[derive(Default)]
struct Probe {
    marker: Arc<()>,
    calls: Mutex<Vec<Payload>>,
    delivered: Mutex<Vec<Payload>>,
    transaction_addresses: Mutex<Vec<usize>>,
    second_addresses: Mutex<Vec<usize>>,
    shared: AtomicBool,
    fail_tx: Mutex<Option<Error>>,
    fail_balance: Mutex<Option<Error>>,
}
fn key(key: Option<WalletKey>) -> i64 {
    match key {
        Some(WalletKey::Integer(actual)) => actual,
        other => panic!("actual SQL key {other:?}"),
    }
}
impl Probe {
    fn wallet_payload(
        &self,
        wallet: &Wallet,
        role: &'static str,
        amount: Option<String>,
    ) -> Payload {
        Payload {
            role,
            id: key(wallet.key()),
            wallet: key(wallet.key()),
            amount,
            uuid: wallet.uuid(),
            state_ptr: Arc::as_ptr(wallet.record_state().unwrap()) as usize,
            marker: self.marker.clone(),
        }
    }
    fn clear(&self) {
        self.calls.lock().unwrap().clear();
        self.delivered.lock().unwrap().clear();
        self.transaction_addresses.lock().unwrap().clear();
        self.second_addresses.lock().unwrap().clear();
    }
}
impl WalletCreatedEventAssembler for Probe {
    fn create(&self, wallet: &Wallet) -> Result<AssembledEvent, Error> {
        let payload = self.wallet_payload(wallet, "wallet", None);
        self.calls.lock().unwrap().push(payload.clone());
        Ok(if self.shared.load(Ordering::SeqCst) {
            AssembledEvent::new(SharedWalletBalance(payload))
        } else {
            AssembledEvent::new(CustomWallet(payload))
        })
    }
}
impl TransactionCreatedEventAssembler for Probe {
    fn create(&self, transaction: &Transaction) -> Result<AssembledEvent, Error> {
        let payload = Payload {
            role: "transaction",
            id: key(transaction.key()),
            wallet: key(transaction.wallet_key()),
            amount: Some(transaction.amount()),
            uuid: transaction.uuid(),
            state_ptr: Arc::as_ptr(transaction.record_state().unwrap()) as usize,
            marker: self.marker.clone(),
        };
        self.calls.lock().unwrap().push(payload.clone());
        if let Some(actual) = self.fail_tx.lock().unwrap().clone() {
            return Err(actual);
        }
        Ok(AssembledEvent::new(CustomTransaction(payload)))
    }
}
impl BalanceUpdatedEventAssembler for Probe {
    fn create(&self, wallet: &Wallet) -> Result<AssembledEvent, Error> {
        // Source BalanceUpdated assembler reads ORIGINAL after committed sync.
        let amount = match wallet
            .record_state()
            .unwrap()
            .original_attribute("balance")
            .unwrap()
        {
            AttributeValue::Text(actual) => actual,
            other => panic!("actual committed exact balance text {other:?}"),
        };
        let payload = self.wallet_payload(wallet, "balance", Some(amount));
        self.calls.lock().unwrap().push(payload.clone());
        if let Some(actual) = self.fail_balance.lock().unwrap().clone() {
            return Err(actual);
        }
        Ok(if self.shared.load(Ordering::SeqCst) {
            AssembledEvent::new(SharedWalletBalance(payload))
        } else {
            AssembledEvent::new(CustomBalance(payload))
        })
    }
}
fn app() -> laravel::Application {
    let probe = Arc::new(Probe::default());
    let stored = probe.clone();
    crate::support::app_builder()
        .with_services(move |services| {
            let stored = stored.clone();
            services.singleton_as(move |_| {
                let stored = stored.clone();
                async move { Ok(stored) }
            });
            services.singleton_as(async |app| {
                Ok(app.resolve::<Probe>().await? as Arc<dyn WalletCreatedEventAssembler>)
            });
            services.singleton_as(async |app| {
                Ok(app.resolve::<Probe>().await? as Arc<dyn TransactionCreatedEventAssembler>)
            });
            services.singleton_as(async |app| {
                Ok(app.resolve::<Probe>().await? as Arc<dyn BalanceUpdatedEventAssembler>)
            });
        })
        .with_events(move |events, _| {
            macro_rules! listen {
                ($kind:ty) => {{
                    let probe = probe.clone();
                    events.listen_at_dispatch(move |event: laravel::event::Event<$kind>| {
                        let probe = probe.clone();
                        async move {
                            assert!(Arc::ptr_eq(&event.0.marker, &probe.marker));
                            probe.delivered.lock().unwrap().push(event.0.clone());
                            Ok::<(), laravel::Error>(())
                        }
                    });
                }};
            }
            listen!(CustomWallet);
            listen!(CustomBalance);
            listen!(SharedWalletBalance);
            let first = probe.clone();
            events.listen_at_dispatch(move |event: laravel::event::Event<CustomTransaction>| {
                let probe = first.clone();
                async move {
                    assert!(Arc::ptr_eq(&event.0.marker, &probe.marker));
                    probe
                        .transaction_addresses
                        .lock()
                        .unwrap()
                        .push((&*event as *const CustomTransaction) as usize);
                    probe.delivered.lock().unwrap().push(event.0.clone());
                    Ok::<(), laravel::Error>(())
                }
            });
            let second = probe.clone();
            events.listen_at_dispatch(move |event: laravel::event::Event<CustomTransaction>| {
                let probe = second.clone();
                async move {
                    probe
                        .second_addresses
                        .lock()
                        .unwrap()
                        .push((&*event as *const CustomTransaction) as usize);
                    Ok::<(), laravel::Error>(())
                }
            });
        })
        .create()
}
async fn rows() -> u64 {
    laravel::db::table(jwallet::persistence::physical(
        &jwallet::persistence::transaction_table(),
    ))
    .count()
    .await
    .unwrap()
}
async fn sql_balance(wallet: &Wallet) -> String {
    #[derive(laravel::db::FromRow)]
    struct Row {
        balance: String,
    }
    laravel::db::table(jwallet::persistence::physical(&wallet.get_table()))
        .filter(laravel::db::col("id").eq(key(wallet.key())))
        .get::<Row>()
        .await
        .unwrap()
        .pop()
        .unwrap()
        .balance
}
fn roles(events: &[Payload]) -> Vec<&'static str> {
    events.iter().map(|event| event.role).collect()
}
fn assert_failed(actual: &Error, previous: &Error) {
    assert_eq!(
        (actual.kind(), actual.code()),
        (ErrorKind::TransactionFailed, "1024")
    );
    assert!(actual.previous().unwrap().same_instance(previous));
}
#[laravel::test(app=app)]
async fn configured_assemblers_receive_real_models_and_dispatch_same_typed_payload(
    _app: laravel::Application,
) {
    let user = UserFactory::create().await.unwrap();
    let transaction = user.deposit(10).await.unwrap();
    let wallet = user.wallet().await.unwrap();
    let probe = laravel::resolve::<Probe>().await.unwrap();
    let calls = probe.calls.lock().unwrap().clone();
    let delivered = probe.delivered.lock().unwrap().clone();
    assert_eq!(roles(&calls), ["wallet", "transaction", "balance"]);
    assert_eq!(roles(&delivered), ["wallet", "transaction", "balance"]);
    for payload in [&calls[0], &calls[2]] {
        assert_eq!(payload.id, key(wallet.key()));
        assert_eq!(payload.uuid, wallet.uuid());
        assert_eq!(
            payload.state_ptr,
            Arc::as_ptr(wallet.record_state().unwrap()) as usize
        );
    }
    assert_eq!(calls[1].id, key(transaction.key()));
    assert_eq!(calls[1].wallet, key(wallet.key()));
    assert_eq!(calls[1].uuid, transaction.uuid());
    assert_eq!(calls[1].amount.as_deref(), Some("10"));
    assert_eq!(
        calls[1].state_ptr,
        Arc::as_ptr(transaction.record_state().unwrap()) as usize
    );
    assert_eq!(calls[2].amount.as_deref(), Some("10"));
    assert_eq!(
        *probe.transaction_addresses.lock().unwrap(),
        *probe.second_addresses.lock().unwrap()
    );
    assert_eq!(probe.transaction_addresses.lock().unwrap().len(), 1);
    assert_eq!(sql_balance(&wallet).await, "10");
    assert_eq!(rows().await, 1);
}
#[laravel::test(app=app)]
async fn transaction_assembler_failure_rolls_back_before_any_dispatch(_app: laravel::Application) {
    let user = UserFactory::create().await.unwrap();
    let wallet = user.wallet().await.unwrap();
    wallet.save_or_fail().await.unwrap();
    let probe = laravel::resolve::<Probe>().await.unwrap();
    probe.clear();
    let expected = Error::runtime("actual transaction assembler failure");
    *probe.fail_tx.lock().unwrap() = Some(expected.clone());
    let actual = match user.deposit(20).await {
        Err(error) => error,
        Ok(_) => panic!("actual unexpected success"),
    };
    assert_failed(&actual, &expected);
    assert_eq!(roles(&probe.calls.lock().unwrap()), ["transaction"]);
    assert!(probe.delivered.lock().unwrap().is_empty());
    assert_eq!(sql_balance(&wallet).await, "0");
    assert_eq!(user.balance_int().await.unwrap(), 0);
    assert_eq!(rows().await, 0);
}
#[laravel::test(app=app)]
async fn balance_assembler_failure_after_commit_flushes_prior_transaction_and_keeps_money(
    _app: laravel::Application,
) {
    let user = UserFactory::create().await.unwrap();
    user.deposit(100).await.unwrap();
    let wallet = user.wallet().await.unwrap();
    let probe = laravel::resolve::<Probe>().await.unwrap();
    probe.clear();
    let expected = Error::runtime("actual balance assembler failure");
    *probe.fail_balance.lock().unwrap() = Some(expected.clone());
    let actual = match user.deposit(20).await {
        Err(error) => error,
        Ok(_) => panic!("actual unexpected success"),
    };
    assert_failed(&actual, &expected);
    assert_eq!(
        roles(&probe.calls.lock().unwrap()),
        ["transaction", "balance"]
    );
    assert_eq!(roles(&probe.delivered.lock().unwrap()), ["transaction"]); // PHP finally flush
    assert_eq!(sql_balance(&wallet).await, "120");
    assert_eq!(user.balance_int().await.unwrap(), 120);
    assert_eq!(rows().await, 2);
}
#[laravel::test(app=app)]
async fn same_concrete_type_across_two_roles_groups_by_actual_type_first_seen(
    _app: laravel::Application,
) {
    let probe = laravel::resolve::<Probe>().await.unwrap();
    probe.shared.store(true, Ordering::SeqCst);
    let user = UserFactory::create().await.unwrap();
    laravel::db::transaction(async |_tx| {
        user.deposit(10).await?;
        assert!(probe.delivered.lock().unwrap().is_empty());
        assert_eq!(
            roles(&probe.calls.lock().unwrap()),
            ["wallet", "transaction"]
        );
        Ok(())
    })
    .await
    .unwrap();
    assert_eq!(
        roles(&probe.calls.lock().unwrap()),
        ["wallet", "transaction", "balance"]
    );
    assert_eq!(
        roles(&probe.delivered.lock().unwrap()),
        ["wallet", "balance", "transaction"]
    );
    assert_eq!(rows().await, 1);
    assert_eq!(user.balance_int().await.unwrap(), 10);
}
#[laravel::test(app=app)]
async fn net_zero_commit_does_not_invoke_balance_assembler(_app: laravel::Application) {
    let user = UserFactory::create().await.unwrap();
    user.deposit(100).await.unwrap();
    let probe = laravel::resolve::<Probe>().await.unwrap();
    probe.clear();
    laravel::db::transaction(async |_tx| {
        user.deposit(20).await?;
        user.withdraw(20).await?;
        assert!(probe.delivered.lock().unwrap().is_empty());
        Ok(())
    })
    .await
    .unwrap();
    assert_eq!(
        roles(&probe.calls.lock().unwrap()),
        ["transaction", "transaction"]
    );
    assert_eq!(
        roles(&probe.delivered.lock().unwrap()),
        ["transaction", "transaction"]
    );
    assert_eq!(sql_balance(&user.wallet().await.unwrap()).await, "100");
    assert_eq!(user.balance_int().await.unwrap(), 100);
    assert_eq!(rows().await, 3);
}
