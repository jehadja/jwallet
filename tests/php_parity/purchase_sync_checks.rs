//! Actual purchase batches cross the configured repository once before relations.
use crate::support::{buyers::BuyerFactory, items::ItemFactory};
use jwallet::{
    Error,
    models::{Transfer, WalletTarget},
    payment::PaymentService,
    transfer::{PurchaseRepository, SqlPurchaseRepository, TransferStatus},
};
use laravel::db::{self, values};
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicUsize, Ordering},
};
struct CountingClock {
    calls: AtomicUsize,
}
impl jwallet::clock::ClockService for CountingClock {
    fn now(&self) -> Result<laravel::time::ZonedDateTime, Error> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        Ok(laravel::now())
    }
}
#[derive(Clone, Debug)]
struct Observation {
    ids: Vec<i64>,
    rows: u64,
    relations_loaded: bool,
}
#[derive(Default)]
struct RecordingRepository {
    calls: Mutex<Vec<Observation>>,
    failure: Mutex<Option<Error>>,
}
#[async_trait::async_trait]
impl PurchaseRepository for RecordingRepository {
    async fn sync_by_transfers(&self, transfers: &[Arc<Transfer>]) -> Result<(), Error> {
        let tables = jwallet::persistence::tables();
        let observation = Observation {
            ids: transfers
                .iter()
                .map(|transfer| key(transfer.key()))
                .collect(),
            rows: db::table(tables.physical(&tables.transfer))
                .count()
                .await
                .map_err(Error::from_framework_transport)?,
            relations_loaded: transfers.iter().any(|transfer| {
                ["from", "to", "withdraw", "deposit"]
                    .iter()
                    .any(|relation| transfer.relation_loaded(relation))
            }),
        };
        self.calls.lock().unwrap().push(observation);
        let failure = self.failure.lock().unwrap().clone();
        if let Some(error) = failure {
            return Err(error);
        }
        SqlPurchaseRepository.sync_by_transfers(transfers).await
    }
    async fn update_status_by_transfer_ids(
        &self,
        status: TransferStatus,
        ids: &[i64],
    ) -> Result<usize, Error> {
        SqlPurchaseRepository
            .update_status_by_transfer_ids(status, ids)
            .await
    }
}
fn builder() -> laravel::foundation::ApplicationBuilder {
    crate::support::app_builder().with_services(|services| {
        services.singleton(async |_| {
            Ok(CountingClock {
                calls: AtomicUsize::new(0),
            })
        });
        services.singleton_as(async |app| {
            Ok(app.resolve::<CountingClock>().await? as Arc<dyn jwallet::clock::ClockService>)
        });
    })
}
fn clock_app() -> laravel::Application {
    builder().create()
}
fn recording_app() -> laravel::Application {
    builder()
        .with_services(|services| {
            services.singleton(async |_| Ok(RecordingRepository::default()));
            services.singleton_as(async |app| {
                Ok(app.resolve::<RecordingRepository>().await? as Arc<dyn PurchaseRepository>)
            });
        })
        .create()
}
fn key(key: Option<jwallet::state::WalletKey>) -> i64 {
    match key.unwrap() {
        jwallet::state::WalletKey::Integer(key) => key,
        _ => panic!("integer SQL transfer key"),
    }
}
async fn count(table: &str) -> u64 {
    db::table(jwallet::persistence::physical(table))
        .count()
        .await
        .unwrap()
}
#[laravel::test(app=recording_app)]
async fn paid_cart_syncs_the_complete_batch_once_before_exposing_relations(
    _app: laravel::Application,
) {
    let buyer = BuyerFactory::create().await.unwrap();
    let first = ItemFactory::create("first", 10, 2).await.unwrap();
    let second = ItemFactory::create("second", 20, 2).await.unwrap();
    buyer.deposit(100).await.unwrap();
    let cart = laravel::resolve::<jwallet::cart::Cart<'static>>()
        .await
        .unwrap()
        .with_item(&first, 1, None, None)
        .unwrap()
        .with_item(&second, 1, None, None)
        .unwrap();
    let transfers = laravel::resolve::<PaymentService>()
        .await
        .unwrap()
        .pay_cart(&buyer, &cart, false)
        .await
        .unwrap();
    assert_eq!(transfers.len(), 2);
    assert_eq!(buyer.balance_int().await.unwrap(), 68);
    let repo = laravel::resolve::<RecordingRepository>().await.unwrap();
    let calls = repo.calls.lock().unwrap().clone();
    assert_eq!(
        calls.len(),
        1,
        "one configured purchase sync for the complete eligible batch"
    );
    assert_eq!(
        calls[0].ids,
        transfers
            .iter()
            .map(|(_, transfer)| key(transfer.key()))
            .collect::<Vec<_>>()
    );
    assert_eq!(calls[0].rows, 2);
    assert!(!calls[0].relations_loaded);
    for (_, transfer) in &transfers {
        assert_eq!(transfer.status(), TransferStatus::Paid);
        for relation in ["from", "to", "withdraw", "deposit"] {
            assert!(transfer.relation_loaded(relation));
        }
    }
    assert_eq!(count(&jwallet::persistence::tables().purchase).await, 2);
}
#[laravel::test(app=recording_app)]
async fn configured_sync_failure_rolls_back_both_products_and_all_financial_rows(
    _app: laravel::Application,
) {
    let buyer = BuyerFactory::create().await.unwrap();
    let first = ItemFactory::create("first", 10, 2).await.unwrap();
    let second = ItemFactory::create("second", 20, 2).await.unwrap();
    buyer.deposit(100).await.unwrap();
    let wallet = laravel::resolve::<jwallet::wallet::WalletService>()
        .await
        .unwrap();
    let first_wallet = wallet.wallet_for(&first).await.unwrap();
    first_wallet.save_or_fail().await.unwrap();
    assert_eq!(first_wallet.balance_int().await.unwrap(), 0);
    let second_wallet = wallet.wallet_for(&second).await.unwrap();
    second_wallet.save_or_fail().await.unwrap();
    assert_eq!(second_wallet.balance_int().await.unwrap(), 0);
    let repo = laravel::resolve::<RecordingRepository>().await.unwrap();
    let expected = Error::runtime("actual configured purchase batch failure");
    *repo.failure.lock().unwrap() = Some(expected.clone());
    let cart = laravel::resolve::<jwallet::cart::Cart<'static>>()
        .await
        .unwrap()
        .with_item(&first, 1, None, None)
        .unwrap()
        .with_item(&second, 1, None, None)
        .unwrap();
    let result = laravel::resolve::<PaymentService>()
        .await
        .unwrap()
        .pay_cart(&buyer, &cart, false)
        .await;
    let error = result
        .err()
        .expect("configured purchase sync failure must abort the real cart");
    let mut cause = &error;
    while !cause.same_instance(&expected) {
        cause = cause
            .previous()
            .expect("the actual configured cause must remain in the chain");
    }
    assert_eq!(repo.calls.lock().unwrap().len(), 1);
    assert_eq!(buyer.balance_int().await.unwrap(), 100);
    assert_eq!(first_wallet.balance_int().await.unwrap(), 0);
    assert_eq!(second_wallet.balance_int().await.unwrap(), 0);
    let tables = jwallet::persistence::tables();
    assert_eq!(count(&tables.transaction).await, 1);
    assert_eq!(count(&tables.transfer).await, 0);
    assert_eq!(count(&tables.purchase).await, 0);
}
#[laravel::test(app=recording_app)]
async fn gift_sync_preserves_repository_relation_state(_app: laravel::Application) {
    let buyer = BuyerFactory::create().await.unwrap();
    let recipient = BuyerFactory::create().await.unwrap();
    let product = ItemFactory::create("gift", 10, 2).await.unwrap();
    buyer.deposit(100).await.unwrap();
    let transfer = laravel::resolve::<jwallet::gift::GiftService>()
        .await
        .unwrap()
        .gift(&buyer, WalletTarget::Holder(&recipient), &product, false)
        .await
        .unwrap();
    assert_eq!(transfer.status(), TransferStatus::Gift);
    let repo = laravel::resolve::<RecordingRepository>().await.unwrap();
    let calls = repo.calls.lock().unwrap().clone();
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].ids, vec![key(transfer.key())]);
    assert!(!calls[0].relations_loaded);
    assert!(!transfer.relation_loaded("from"));
    assert_eq!(count(&jwallet::persistence::tables().purchase).await, 1);
}
#[laravel::test(app=recording_app)]
async fn ordinary_transfers_and_empty_carts_do_not_call_purchase_sync(_app: laravel::Application) {
    let buyer = BuyerFactory::create().await.unwrap();
    let recipient = BuyerFactory::create().await.unwrap();
    buyer.deposit(100).await.unwrap();
    let transfer = buyer.transfer(&recipient, 3).await.unwrap();
    assert_eq!(transfer.status(), TransferStatus::Transfer);
    let cart = laravel::resolve::<jwallet::cart::Cart<'static>>()
        .await
        .unwrap();
    assert!(
        laravel::resolve::<PaymentService>()
            .await
            .unwrap()
            .pay_cart(&buyer, &*cart, false)
            .await
            .is_err()
    );
    assert!(
        laravel::resolve::<RecordingRepository>()
            .await
            .unwrap()
            .calls
            .lock()
            .unwrap()
            .is_empty()
    );
    assert_eq!(count(&jwallet::persistence::tables().purchase).await, 0);
}
#[derive(db::FromRow)]
struct PurchaseDates {
    transfer_id: i64,
    created_at: laravel::time::Timestamp,
    updated_at: laravel::time::Timestamp,
}
#[laravel::test(app=clock_app)]
async fn default_sync_captures_clock_once_and_upsert_preserves_original_creation(
    _app: laravel::Application,
) {
    let buyer = BuyerFactory::create().await.unwrap();
    let first = ItemFactory::create("first", 10, 2).await.unwrap();
    let second = ItemFactory::create("second", 20, 2).await.unwrap();
    buyer.deposit(100).await.unwrap();
    let cart = laravel::resolve::<jwallet::cart::Cart<'static>>()
        .await
        .unwrap()
        .with_item(&first, 1, None, None)
        .unwrap()
        .with_item(&second, 1, None, None)
        .unwrap();
    let transfers = laravel::resolve::<PaymentService>()
        .await
        .unwrap()
        .pay_cart(&buyer, &cart, false)
        .await
        .unwrap();
    let transfers: Vec<_> = transfers
        .into_iter()
        .map(|(_, transfer)| transfer)
        .collect();
    let table = jwallet::persistence::physical(&jwallet::persistence::tables().purchase);
    let original = laravel::time::Timestamp::from_second(1_600_000_000).unwrap();
    db::table(table.clone())
        .filter(db::col("transfer_id").eq(key(transfers[0].key())))
        .update(values! {created_at:original})
        .await
        .unwrap();
    let clock = laravel::resolve::<CountingClock>().await.unwrap();
    let before = clock.calls.load(Ordering::SeqCst);
    SqlPurchaseRepository
        .sync_by_transfers(&transfers)
        .await
        .unwrap();
    assert_eq!(
        clock.calls.load(Ordering::SeqCst) - before,
        1,
        "one actual clock sample shared by the SQL upsert batch"
    );
    let rows = db::table(table)
        .order_by(db::col("transfer_id").asc())
        .get::<PurchaseDates>()
        .await
        .unwrap();
    assert_eq!(rows.len(), 2);
    assert_eq!(
        rows.iter()
            .find(|row| row.transfer_id == key(transfers[0].key()))
            .unwrap()
            .created_at,
        original
    );
    assert_eq!(rows[0].updated_at, rows[1].updated_at);
}
