//! Confirmation changes the existing SQL ledger row and its actual wallet balance.
use crate::support::users::UserFactory;
use jwallet::{ErrorKind, config::WalletTables, models::Transaction, state::WalletKey};

async fn assert_confirmed_row(transaction: &Transaction, confirmed: bool) {
    let id = match transaction.key() {
        Some(WalletKey::Integer(id)) => id,
        _ => panic!("confirmation requires a real persisted transaction"),
    };
    let tables = laravel::resolve::<WalletTables>().await.unwrap();
    assert_eq!(
        laravel::db::table(tables.physical(&tables.transaction))
            .filter(laravel::db::col("id").eq(id))
            .filter(laravel::db::col("confirmed").eq(confirmed))
            .count()
            .await
            .unwrap(),
        1
    );
    assert_eq!(
        laravel::db::table(tables.physical(&tables.transaction))
            .count()
            .await
            .unwrap(),
        1
    );
}

#[laravel::test(app = crate::support::create_app)]
async fn unconfirmed_sql_deposit_is_operational_before_confirmation(_app: laravel::Application) {
    let user = UserFactory::create().await.unwrap();
    let transaction = user.deposit_with_options(100, None, false).await.unwrap();
    assert!(!transaction.confirmed());
    assert_eq!(transaction.amount(), "100");
    assert_eq!(user.balance_int().await.unwrap(), 0);
    assert_confirmed_row(&transaction, false).await;
}

#[laravel::test(app = crate::support::create_app)]
async fn confirming_then_resetting_updates_one_row_and_the_actual_balance(
    _app: laravel::Application,
) {
    let user = UserFactory::create().await.unwrap();
    let wallet = user.wallet().await.unwrap();
    let metadata = serde_json::json!({"reference":"pending-100"});
    let transaction = user
        .deposit_with_options(100, Some(metadata.clone()), false)
        .await
        .unwrap();
    assert!(wallet.confirm(&transaction).await.unwrap());
    assert!(transaction.confirmed());
    assert_eq!(transaction.meta(), Some(metadata.clone()));
    assert_eq!(user.balance_int().await.unwrap(), 100);
    assert_confirmed_row(&transaction, true).await;
    assert!(wallet.reset_confirm(&transaction).await.unwrap());
    assert!(!transaction.confirmed());
    assert_eq!(transaction.meta(), Some(metadata));
    assert_eq!(user.balance_int().await.unwrap(), 0);
    assert_confirmed_row(&transaction, false).await;
}

#[laravel::test(app = crate::support::create_app)]
async fn repeated_confirmation_and_reset_keep_their_distinct_safe_contracts(
    _app: laravel::Application,
) {
    let user = UserFactory::create().await.unwrap();
    let transaction = user.deposit(100).await.unwrap();
    let wallet = user.wallet().await.unwrap();
    let error = wallet.confirm(&transaction).await.unwrap_err();
    assert_eq!(
        (error.kind(), error.code()),
        (ErrorKind::ConfirmedInvalid, "4")
    );
    assert!(wallet.safe_confirm(&transaction).await.unwrap());
    assert_eq!(user.balance_int().await.unwrap(), 100);
    assert!(wallet.reset_confirm(&transaction).await.unwrap());
    let error = wallet.reset_confirm(&transaction).await.unwrap_err();
    assert_eq!(
        (error.kind(), error.code()),
        (ErrorKind::UnconfirmedInvalid, "8")
    );
    assert!(wallet.safe_reset_confirm(&transaction).await.unwrap());
    assert_eq!(user.balance_int().await.unwrap(), 0);
    assert_confirmed_row(&transaction, false).await;
}

#[laravel::test(app = crate::support::create_app)]
async fn forced_withdrawal_confirmation_can_overdraw_where_normal_and_safe_do_not(
    _app: laravel::Application,
) {
    let user = UserFactory::create().await.unwrap();
    let wallet = user.wallet().await.unwrap();
    let transaction = wallet.force_withdraw(50, None, false).await.unwrap();
    let error = wallet.confirm(&transaction).await.unwrap_err();
    assert_eq!(
        (error.kind(), error.code()),
        (ErrorKind::BalanceIsEmpty, "2")
    );
    assert!(!wallet.safe_confirm(&transaction).await.unwrap());
    assert!(!transaction.confirmed());
    assert_eq!(user.balance_int().await.unwrap(), 0);
    assert!(wallet.force_confirm(&transaction).await.unwrap());
    assert!(transaction.confirmed());
    assert_eq!(user.balance_int().await.unwrap(), -50);
    assert_confirmed_row(&transaction, true).await;
    assert!(wallet.reset_confirm(&transaction).await.unwrap());
    assert_eq!(user.balance_int().await.unwrap(), 0);
    assert_confirmed_row(&transaction, false).await;
}

#[laravel::test(app = crate::support::create_app)]
async fn another_wallet_cannot_confirm_or_reset_a_transaction(_app: laravel::Application) {
    let owner = UserFactory::create().await.unwrap();
    let other = UserFactory::create().await.unwrap();
    let transaction = owner.deposit_with_options(100, None, false).await.unwrap();
    let owner_wallet = owner.wallet().await.unwrap();
    let other_wallet = other.wallet().await.unwrap();
    let error = other_wallet.confirm(&transaction).await.unwrap_err();
    assert_eq!(
        (error.kind(), error.code()),
        (ErrorKind::WalletOwnerInvalid, "64")
    );
    assert!(!other_wallet.safe_confirm(&transaction).await.unwrap());
    let error = other_wallet.force_confirm(&transaction).await.unwrap_err();
    assert_eq!(
        (error.kind(), error.code()),
        (ErrorKind::WalletOwnerInvalid, "64")
    );
    assert!(!transaction.confirmed());
    assert!(owner_wallet.confirm(&transaction).await.unwrap());
    let error = other_wallet.reset_confirm(&transaction).await.unwrap_err();
    assert_eq!(
        (error.kind(), error.code()),
        (ErrorKind::WalletOwnerInvalid, "64")
    );
    assert!(!other_wallet.safe_reset_confirm(&transaction).await.unwrap());
    assert!(transaction.confirmed());
    assert_eq!(owner.balance_int().await.unwrap(), 100);
    assert_eq!(other.balance_int().await.unwrap(), 0);
    assert_confirmed_row(&transaction, true).await;
}

#[laravel::test(app = crate::support::create_app)]
async fn force_confirm_and_reset_refresh_a_stale_transaction_before_deciding(
    _app: laravel::Application,
) {
    let user = UserFactory::create().await.unwrap();
    let transaction = user.deposit_with_options(100, None, false).await.unwrap();
    let stale = Transaction::query()
        .where_wallet_id(transaction.wallet_key())
        .first()
        .await
        .unwrap()
        .unwrap();
    assert_eq!(stale.key(), transaction.key());
    let wallet = user.wallet().await.unwrap();
    assert!(wallet.force_confirm(&transaction).await.unwrap());
    assert!(
        !stale.confirmed(),
        "independently hydrated record stays stale until refreshed"
    );
    let error = wallet.force_confirm(&stale).await.unwrap_err();
    assert_eq!(
        (error.kind(), error.code()),
        (ErrorKind::ConfirmedInvalid, "4")
    );
    assert!(
        stale.confirmed(),
        "force-confirm checked the actual refreshed flag"
    );
    assert_eq!(user.balance_int().await.unwrap(), 100);
    assert!(wallet.reset_confirm(&stale).await.unwrap());
    assert!(!stale.confirmed());
    assert_eq!(user.balance_int().await.unwrap(), 0);
    assert_confirmed_row(&stale, false).await;
}
