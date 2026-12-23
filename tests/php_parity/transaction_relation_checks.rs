//! Actual transaction relationships retain native objects/nulls and support batch eager loading.
use crate::support::users::UserFactory;
use jwallet::{config::WalletTables, models::Transaction, records::AttributeValue};
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};
async fn wallet_reads() -> Arc<AtomicUsize> {
    let table = laravel::resolve::<WalletTables>().await.unwrap();
    let table = table.physical(&table.wallet);
    let count = Arc::new(AtomicUsize::new(0));
    let capture = count.clone();
    laravel::db::listen(move |query| {
        if query.sql.to_ascii_lowercase().starts_with("select") && query.sql.contains(&table) {
            capture.fetch_add(1, Ordering::SeqCst);
        }
    });
    count
}
#[laravel::test(app=crate::support::create_app)]
async fn lazy_wallet_retains_actual_object_and_unsaved_attributes(_app: laravel::Application) {
    let user = UserFactory::create().await.unwrap();
    let tx = user.deposit(1).await.unwrap();
    let reads = wallet_reads().await;
    let first = tx.wallet().await.unwrap().unwrap();
    first.set_name("unsaved related wallet").unwrap();
    let second = tx.wallet().await.unwrap().unwrap();
    assert!(Arc::ptr_eq(&first, &second));
    assert_eq!(second.name(), "unsaved related wallet");
    assert_eq!(reads.load(Ordering::SeqCst), 1);
}
#[laravel::test(app=crate::support::create_app)]
async fn lazy_payable_retains_the_actual_resolved_native_model(_app: laravel::Application) {
    let user = UserFactory::create().await.unwrap();
    let tx = user.deposit(1).await.unwrap();
    let first = tx.payable().await.unwrap().unwrap();
    let second = tx.payable().await.unwrap().unwrap();
    assert!(Arc::ptr_eq(&first, &second));
    assert!(first.as_any().is::<crate::support::users::User>());
}
#[laravel::test(app=crate::support::create_app)]
async fn with_wallet_get_eager_loads_once_and_shares_matching_wallet_objects(
    _app: laravel::Application,
) {
    let user = UserFactory::create().await.unwrap();
    user.deposit(1).await.unwrap();
    user.deposit(2).await.unwrap();
    let reads = wallet_reads().await;
    let txs = Transaction::with_wallet().get().await.unwrap();
    assert_eq!(txs.len(), 2);
    assert_eq!(reads.load(Ordering::SeqCst), 1);
    let first = txs[0].wallet().await.unwrap().unwrap();
    let second = txs[1].wallet().await.unwrap().unwrap();
    assert!(Arc::ptr_eq(&first, &second));
    first.set_name("shared eager wallet").unwrap();
    assert_eq!(second.name(), "shared eager wallet");
    assert_eq!(reads.load(Ordering::SeqCst), 1);
}
#[laravel::test(app=crate::support::create_app)]
async fn with_wallet_first_performs_the_relationship_query_before_returning(
    _app: laravel::Application,
) {
    let user = UserFactory::create().await.unwrap();
    user.deposit(1).await.unwrap();
    let reads = wallet_reads().await;
    let tx = Transaction::with_wallet().first().await.unwrap().unwrap();
    assert_eq!(reads.load(Ordering::SeqCst), 1);
    assert!(tx.wallet().await.unwrap().is_some());
    assert_eq!(reads.load(Ordering::SeqCst), 1);
}
#[laravel::test(app=crate::support::create_app)]
async fn missing_related_wallet_is_cached_as_null(_app: laravel::Application) {
    let user = UserFactory::create().await.unwrap();
    let tx = user.deposit(1).await.unwrap();
    tx.record_state()
        .unwrap()
        .set_attribute("wallet_id", AttributeValue::Integer(999999));
    let reads = wallet_reads().await;
    assert!(tx.wallet().await.unwrap().is_none());
    assert!(tx.wallet().await.unwrap().is_none());
    assert_eq!(reads.load(Ordering::SeqCst), 1);
}
