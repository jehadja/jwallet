//! Real SQL status updates and refund repository replacement rollback.
use crate::support::{buyers::BuyerFactory, items::ItemFactory};
use jwallet::{
    Error,
    payment::PaymentService,
    transfer::{TransferRepository, TransferService, TransferStatus},
};
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, Ordering},
};
fn key(value: Option<jwallet::state::WalletKey>) -> i64 {
    match value.unwrap() {
        jwallet::state::WalletKey::Integer(value) => value,
        _ => panic!("integer SQL key"),
    }
}
#[derive(Default)]
struct RefusingTransferRepository {
    refuse: AtomicBool,
    calls: Mutex<Vec<(TransferStatus, Vec<i64>)>>,
}
#[async_trait::async_trait]
impl TransferRepository for RefusingTransferRepository {
    async fn update_status_by_ids(
        &self,
        status: TransferStatus,
        ids: &[i64],
    ) -> Result<usize, Error> {
        self.calls.lock().unwrap().push((status, ids.to_vec()));
        if self.refuse.load(Ordering::SeqCst) {
            Ok(0)
        } else {
            jwallet::transfer::SqlTransferRepository
                .update_status_by_ids(status, ids)
                .await
        }
    }
}
fn override_app() -> laravel::Application {
    crate::support::app_builder()
        .with_services(|services| {
            services.singleton(async |_| Ok(RefusingTransferRepository::default()));
            services.singleton_as(async |app| {
                Ok(app.resolve::<RefusingTransferRepository>().await?
                    as Arc<dyn TransferRepository>)
            });
        })
        .create()
}
#[laravel::test(app=crate::support::create_app)]
async fn default_transfer_service_resolves_and_updates_both_real_status_tables(
    _app: laravel::Application,
) {
    let buyer = BuyerFactory::create().await.unwrap();
    let product = ItemFactory::create("status service", 10, 2).await.unwrap();
    buyer.deposit(100).await.unwrap();
    let transfer = laravel::resolve::<PaymentService>()
        .await
        .unwrap()
        .pay(&buyer, &product, false)
        .await
        .unwrap();
    let service = laravel::resolve::<TransferService>().await.unwrap();
    assert!(
        !service
            .update_status_by_ids(TransferStatus::Refund, &[])
            .await
            .unwrap()
    );
    assert!(
        service
            .update_status_by_ids(TransferStatus::Refund, &[key(transfer.key())])
            .await
            .unwrap()
    );
    let loaded = jwallet::persistence::transfer_by_id(transfer.key().as_ref())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(loaded.status(), TransferStatus::Refund);
    let tables = jwallet::persistence::tables();
    assert_eq!(
        laravel::db::table(tables.physical(&tables.purchase))
            .filter(laravel::db::col("transfer_id").eq(key(transfer.key())))
            .filter(laravel::db::col("status").eq("refund"))
            .count()
            .await
            .unwrap(),
        1
    );
    assert_eq!(buyer.balance_int().await.unwrap(), 89);
}
#[laravel::test(app=override_app)]
async fn repository_count_mismatch_returns_false_and_rolls_back_refund_finances(
    _app: laravel::Application,
) {
    let buyer = BuyerFactory::create().await.unwrap();
    let product = ItemFactory::create("replaceable refund", 10, 2)
        .await
        .unwrap();
    buyer.deposit(100).await.unwrap();
    let payment = laravel::resolve::<PaymentService>().await.unwrap();
    let purchased = payment.pay(&buyer, &product, false).await.unwrap();
    let receiver = laravel::resolve::<dyn jwallet::cast::WalletCast>()
        .await
        .unwrap()
        .get_wallet(jwallet::models::WalletTarget::Holder(&product), true)
        .await
        .unwrap();
    assert_eq!(buyer.balance_int().await.unwrap(), 89);
    assert_eq!(receiver.balance_int().await.unwrap(), 11);
    let repo = laravel::resolve::<RefusingTransferRepository>()
        .await
        .unwrap();
    repo.refuse.store(true, Ordering::SeqCst);
    assert!(
        !payment
            .refund(&buyer, &product, false, false)
            .await
            .unwrap()
    );
    assert_eq!(
        *repo.calls.lock().unwrap(),
        vec![(TransferStatus::Refund, vec![key(purchased.key())])]
    );
    assert_eq!(buyer.balance_int().await.unwrap(), 89);
    assert_eq!(receiver.balance_int().await.unwrap(), 11);
    let tables = jwallet::persistence::tables();
    assert_eq!(
        laravel::db::table(tables.physical(&tables.transaction))
            .count()
            .await
            .unwrap(),
        3
    );
    assert_eq!(
        laravel::db::table(tables.physical(&tables.transfer))
            .count()
            .await
            .unwrap(),
        1
    );
    assert_eq!(
        laravel::db::table(tables.physical(&tables.purchase))
            .filter(laravel::db::col("status").eq("paid"))
            .count()
            .await
            .unwrap(),
        1
    );
    assert_eq!(
        jwallet::persistence::transfer_by_id(purchased.key().as_ref())
            .await
            .unwrap()
            .unwrap()
            .status(),
        TransferStatus::Paid
    );
}

#[laravel::test(app=override_app)]
async fn refused_refund_rolls_back_inside_application_transaction(_app: laravel::Application) {
    let buyer = BuyerFactory::create().await.unwrap();
    let product = ItemFactory::create("replaceable refund", 10, 2)
        .await
        .unwrap();
    buyer.deposit(100).await.unwrap();
    let payment = laravel::resolve::<PaymentService>().await.unwrap();
    let purchased = payment.pay(&buyer, &product, false).await.unwrap();
    let receiver = laravel::resolve::<dyn jwallet::cast::WalletCast>()
        .await
        .unwrap()
        .get_wallet(jwallet::models::WalletTarget::Holder(&product), true)
        .await
        .unwrap();
    assert_eq!(buyer.balance_int().await.unwrap(), 89);
    assert_eq!(receiver.balance_int().await.unwrap(), 11);
    let repo = laravel::resolve::<RefusingTransferRepository>()
        .await
        .unwrap();
    repo.refuse.store(true, Ordering::SeqCst);
    laravel::db::default_connection()
        .unwrap()
        .transaction(async |_| {
            assert!(
                !payment
                    .refund(&buyer, &product, false, false)
                    .await
                    .unwrap()
            );
            Ok::<(), laravel::Error>(())
        })
        .await
        .unwrap();
    assert_eq!(
        *repo.calls.lock().unwrap(),
        vec![(TransferStatus::Refund, vec![key(purchased.key())])]
    );
    assert_eq!(buyer.balance_int().await.unwrap(), 89);
    assert_eq!(receiver.balance_int().await.unwrap(), 11);
    let tables = jwallet::persistence::tables();
    assert_eq!(
        laravel::db::table(tables.physical(&tables.transaction))
            .count()
            .await
            .unwrap(),
        3
    );
    assert_eq!(
        laravel::db::table(tables.physical(&tables.transfer))
            .count()
            .await
            .unwrap(),
        1
    );
    assert_eq!(
        laravel::db::table(tables.physical(&tables.purchase))
            .filter(laravel::db::col("status").eq("paid"))
            .count()
            .await
            .unwrap(),
        1
    );
    assert_eq!(
        jwallet::persistence::transfer_by_id(purchased.key().as_ref())
            .await
            .unwrap()
            .unwrap()
            .status(),
        TransferStatus::Paid
    );
}
