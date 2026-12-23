//! Missing persisted confirmation rows retain native framework errors; safe only absorbs package errors.
use crate::support::users::{User, UserFactory};
use jwallet::{
    Error, ErrorKind, ErrorOrigin,
    config::WalletTables,
    models::{Transaction, Wallet},
    state::WalletKey,
};
use std::sync::Arc;

fn id(key: Option<WalletKey>) -> i64 {
    match key {
        Some(WalletKey::Integer(value)) => value,
        other => panic!("actual persisted integer key: {other:?}"),
    }
}
async fn deleted_transaction(confirmed: bool) -> (User, Arc<Wallet>, Arc<Transaction>) {
    let user = UserFactory::create().await.unwrap();
    let transaction = user
        .deposit_with_options(100, None, confirmed)
        .await
        .unwrap();
    let wallet = user.wallet().await.unwrap();
    assert!(transaction.record_state().unwrap().exists());
    assert_eq!(transaction.confirmed(), confirmed);
    let tables = laravel::resolve::<WalletTables>().await.unwrap();
    let table = tables.physical(&tables.transaction);
    assert_eq!(
        laravel::db::table(table.as_str())
            .filter(laravel::db::col("id").eq(id(transaction.key())))
            .count()
            .await
            .unwrap(),
        1
    );
    assert_eq!(
        laravel::db::table(table.as_str())
            .filter(laravel::db::col("id").eq(id(transaction.key())))
            .delete()
            .await
            .unwrap(),
        1
    );
    assert_eq!(
        laravel::db::table(table.as_str())
            .filter(laravel::db::col("id").eq(id(transaction.key())))
            .count()
            .await
            .unwrap(),
        0
    );
    assert_eq!(
        user.balance_int().await.unwrap(),
        if confirmed { 100 } else { 0 }
    );
    (user, wallet, transaction)
}
fn actual_error(result: Result<bool, Error>) -> Error {
    match result {
        Err(error) => error,
        Ok(value) => panic!("native missing-record failure was absorbed as {value}"),
    }
}
async fn assert_native_missing(error: Error) {
    assert_eq!(
        (error.kind(), error.origin()),
        (ErrorKind::RecordsNotFound, ErrorOrigin::External)
    );
    let native = error
        .native_error::<laravel::model::ModelNotFound>()
        .expect("retain the actual typed native failure after SQL returned no transaction");
    let factories = laravel::resolve::<jwallet::records::ConfiguredRecordFactories>()
        .await
        .unwrap();
    let identity = factories
        .transaction_factory()
        .route()
        .model_identity
        .expect("configured native transaction query type");
    assert_eq!(native.model, identity.rust_name());
    assert_eq!(native.key, None); // refresh uses query first_or_fail, not find_or_fail.
}
async fn assert_unchanged(
    user: &User,
    wallet: &Wallet,
    transaction: &Transaction,
    confirmed: bool,
) {
    let expected = if confirmed { 100 } else { 0 };
    assert_eq!(user.balance_int().await.unwrap(), expected);
    assert_eq!(transaction.confirmed(), confirmed);
    let tables = laravel::resolve::<WalletTables>().await.unwrap();
    let raw = laravel::db::table(tables.physical(&tables.wallet))
        .filter(laravel::db::col("id").eq(id(wallet.key())))
        .value::<String>("balance")
        .await
        .unwrap()
        .unwrap();
    assert_eq!(raw, expected.to_string());
    assert_eq!(
        laravel::db::table(tables.physical(&tables.transaction))
            .filter(laravel::db::col("id").eq(id(transaction.key())))
            .count()
            .await
            .unwrap(),
        0
    );
}

#[laravel::test(app = crate::support::create_app)]
async fn safe_confirm_propagates_deleted_pending_transaction_native_failure(
    _app: laravel::Application,
) {
    let (user, wallet, transaction) = deleted_transaction(false).await;
    assert_native_missing(actual_error(wallet.safe_confirm(&transaction).await)).await;
    assert_unchanged(&user, &wallet, &transaction, false).await;
}

#[laravel::test(app = crate::support::create_app)]
async fn safe_reset_propagates_deleted_confirmed_transaction_native_failure(
    _app: laravel::Application,
) {
    let (user, wallet, transaction) = deleted_transaction(true).await;
    assert_native_missing(actual_error(wallet.safe_reset_confirm(&transaction).await)).await;
    assert_unchanged(&user, &wallet, &transaction, true).await;
}

#[laravel::test(app = crate::support::create_app)]
async fn direct_force_and_reset_retain_native_missing_query_cause(_app: laravel::Application) {
    let (user, wallet, transaction) = deleted_transaction(false).await;
    assert_native_missing(actual_error(wallet.force_confirm(&transaction).await)).await;
    assert_unchanged(&user, &wallet, &transaction, false).await;
    let (user, wallet, transaction) = deleted_transaction(true).await;
    assert_native_missing(actual_error(wallet.reset_confirm(&transaction).await)).await;
    assert_unchanged(&user, &wallet, &transaction, true).await;
}

#[laravel::test(app = crate::support::create_app)]
async fn unsaved_transaction_refresh_is_a_noop_and_reset_reaches_flag_validation(
    _app: laravel::Application,
) {
    let user = UserFactory::create().await.unwrap();
    user.deposit(10).await.unwrap();
    let wallet = user.wallet().await.unwrap();
    let transaction = Transaction::default();
    assert!(!transaction.record_state().unwrap().exists());
    jwallet::persistence::reload_transaction(&transaction)
        .await
        .unwrap();
    let error = wallet.reset_confirm(&transaction).await.unwrap_err();
    assert_eq!(error.kind(), ErrorKind::UnconfirmedInvalid);
    assert_eq!(error.code(), "8");
    assert!(wallet.safe_reset_confirm(&transaction).await.unwrap());
    assert_eq!(user.balance_int().await.unwrap(), 10);
    assert_eq!(Transaction::query().count().await.unwrap(), 1);
}

#[laravel::test(app = crate::support::create_app)]
async fn integrity_stale_transaction_cannot_confirm_reused_key(_app: laravel::Application) {
    let user = UserFactory::create().await.unwrap();
    let pending = user.deposit_with_options(21, None, false).await.unwrap();
    let uuid = pending.uuid();
    let tables = laravel::resolve::<WalletTables>().await.unwrap();
    let table = tables.physical(&tables.transaction);
    let pending_id = id(pending.key());
    let replacement = user.deposit_with_options(21, None, false).await.unwrap();
    assert_eq!(
        laravel::db::table(table.as_str())
            .filter(laravel::db::col("id").eq(pending_id))
            .delete()
            .await
            .unwrap(),
        1
    );
    assert_eq!(
        laravel::db::table(table.as_str())
            .filter(laravel::db::col("id").eq(id(replacement.key())))
            .update(laravel::db::values! {id:pending_id})
            .await
            .unwrap(),
        1
    );
    let wallet = user.wallet().await.unwrap();
    assert_native_missing(actual_error(wallet.safe_confirm(&pending).await)).await;
    assert_eq!(pending.uuid(), uuid);
    assert_eq!(user.balance_int().await.unwrap(), 0);
    assert!(!pending.save().await.unwrap());
    assert_eq!(
        laravel::db::table(table.as_str())
            .filter(laravel::db::col("confirmed").eq(true))
            .count()
            .await
            .unwrap(),
        0
    );
}
