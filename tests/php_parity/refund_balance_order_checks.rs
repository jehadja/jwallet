//! UNREGISTERED source draft; no test execution or feature credit.
//! Source: AtomicService forks only customer; StorageServiceLockDecorator::multiGet
//! emits state hits before backend misses; Regulator::committed uses actual
//! Bookkeeper::multiIncrease return order, not transfer-leg order.
use crate::support::{buyers::BuyerFactory, items::ItemFactory};
use jwallet::{
    events::BalanceUpdatedEvent, models::Wallet, payment::PaymentService, state::WalletKey,
};
use std::sync::{Arc, Mutex};

#[derive(Default)]
struct EventLog {
    balances: Mutex<Vec<(i64, String)>>,
}
fn recording_app() -> laravel::Application {
    let log = Arc::new(EventLog::default());
    let stored = log.clone();
    crate::support::app_builder()
        .with_services(move |services| {
            let stored = stored.clone();
            services.singleton_as(move |_| {
                let stored = stored.clone();
                async move { Ok(stored) }
            });
        })
        .with_events(move |events, _| {
            let log = log.clone();
            events.listen_at_dispatch(move |event: laravel::event::Event<BalanceUpdatedEvent>| {
                let log = log.clone();
                async move {
                    log.balances
                        .lock()
                        .unwrap()
                        .push((event.wallet_id, event.balance.clone()));
                    Ok::<(), laravel::Error>(())
                }
            });
        })
        .create()
}
fn key(wallet: &Wallet) -> i64 {
    match wallet.key() {
        Some(WalletKey::Integer(actual)) => actual,
        other => panic!("actual SQL wallet key must be integer: {other:?}"),
    }
}
async fn sql_balance(wallet: &Wallet) -> String {
    #[derive(laravel::db::FromRow)]
    struct Row {
        balance: String,
    }
    laravel::db::table(jwallet::persistence::physical(&wallet.get_table()))
        .filter(laravel::db::col("id").eq(key(wallet)))
        .get::<Row>()
        .await
        .unwrap()
        .pop()
        .unwrap()
        .balance
}
#[laravel::test(app=recording_app)]
async fn refund_emits_customer_state_hit_before_product_backend_miss(_app: laravel::Application) {
    let buyer = BuyerFactory::create().await.unwrap();
    let product = ItemFactory::create("refund ordering", 59, 1).await.unwrap();
    // The selected fixture adds the actual buyer holder ID (fresh first buyer=1)
    // to the product's stored price59, giving the source operation amount60.
    assert_eq!(buyer.record.id, 1);
    buyer.deposit(60).await.unwrap();
    let payment = laravel::resolve::<PaymentService>().await.unwrap();
    payment.pay(&buyer, &product, false).await.unwrap();
    let buyer_wallet = buyer.wallet().await.unwrap();
    let product_wallet = laravel::resolve::<dyn jwallet::cast::WalletCast>()
        .await
        .unwrap()
        .get_wallet(jwallet::models::WalletTarget::Holder(&product), true)
        .await
        .unwrap();
    assert_eq!(buyer.balance_int().await.unwrap(), 0);
    assert_eq!(product_wallet.balance_int().await.unwrap(), 60);
    assert_eq!(sql_balance(&buyer_wallet).await, "0");
    assert_eq!(sql_balance(&product_wallet).await, "60");
    let log = laravel::resolve::<EventLog>().await.unwrap();
    log.balances.lock().unwrap().clear(); // Keep actual refund dispatch only.
    assert!(
        payment
            .refund(&buyer, &product, false, false)
            .await
            .unwrap()
    );
    assert_eq!(
        *log.balances.lock().unwrap(),
        vec![
            (key(&buyer_wallet), "60".to_owned()),
            (key(&product_wallet), "0".to_owned()),
        ]
    );
    assert_eq!(buyer.balance_int().await.unwrap(), 60);
    assert_eq!(product_wallet.balance_int().await.unwrap(), 0);
    assert_eq!(sql_balance(&buyer_wallet).await, "60");
    assert_eq!(sql_balance(&product_wallet).await, "0");
    assert_eq!(
        laravel::db::table(jwallet::persistence::physical(
            &jwallet::persistence::transaction_table()
        ))
        .count()
        .await
        .unwrap(),
        5
    );
}
