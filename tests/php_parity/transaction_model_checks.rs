//! Independent native record projections and persisted edits on actual SQL transactions.
use crate::support::users::UserFactory;
use jwallet::models::{Transaction, TransactionType};
#[laravel::test(app=crate::support::create_app)]
async fn signed_fractional_projection_uses_the_actual_wallet_scale(_app: laravel::Application) {
    let user = UserFactory::create().await.unwrap();
    user.deposit(5000).await.unwrap();
    let transaction = user.withdraw(2550).await.unwrap();
    assert_eq!(transaction.amount(), "-2550");
    assert_eq!(transaction.amount_float().await.unwrap(), "-25.50");
}
#[laravel::test(app=crate::support::create_app)]
async fn fractional_setter_changes_the_exact_live_amount(_app: laravel::Application) {
    let user = UserFactory::create().await.unwrap();
    let transaction = user.deposit(10).await.unwrap();
    transaction
        .set_transaction_type(TransactionType::Deposit)
        .unwrap();
    transaction.set_amount_float("1.235").await.unwrap();
    assert_eq!(transaction.amount(), "124");
}
#[laravel::test(app=crate::support::create_app)]
async fn saving_metadata_changes_the_existing_sql_row(_app: laravel::Application) {
    let user = UserFactory::create().await.unwrap();
    let transaction = user.deposit(10).await.unwrap();
    transaction
        .set_meta(Some(serde_json::json!({"note":"changed"})))
        .unwrap();
    assert!(transaction.save().await.unwrap());
    let fresh = Transaction::query()
        .where_wallet_id(transaction.wallet_key())
        .first()
        .await
        .unwrap()
        .unwrap();
    assert_eq!(fresh.key(), transaction.key());
    assert_eq!(fresh.meta(), Some(serde_json::json!({"note":"changed"})));
}
