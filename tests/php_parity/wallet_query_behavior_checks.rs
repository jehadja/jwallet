//! Real SQL refresh, exact ledger aggregation and scoped query mutations.
use crate::support::users::UserFactory;
use jwallet::{
    NumberInput,
    config::WalletTables,
    models::{Transaction, TransactionType, Wallet},
    records::AttributeValue,
};
use laravel::db::{col, values};
use std::sync::Arc;

fn exact(value: NumberInput) -> String {
    match value {
        NumberInput::Text(value) => value,
        NumberInput::Integer(value) => value.to_string(),
        NumberInput::LegacyFloat(_) => panic!("ledger aggregation must retain exact amounts"),
    }
}

#[laravel::test(app = crate::support::create_app)]
async fn refresh_reloads_the_existing_shared_configured_record(_app: laravel::Application) {
    let user = UserFactory::create().await.unwrap();
    user.deposit(37).await.unwrap();
    let wallet = user.wallet().await.unwrap();
    let state = wallet.record_state().unwrap().clone();
    state.set_attribute("name", AttributeValue::Text("dirty name".into()));
    state.set_attribute(
        "meta",
        AttributeValue::Json(serde_json::json!({"dirty": true})),
    );
    let tables = laravel::resolve::<WalletTables>().await.unwrap();
    laravel::db::table(tables.physical(&tables.wallet))
        .filter(col("uuid").eq(wallet.uuid()))
        .update(values! {
            name: "database name", balance: "123456789012345678901234567890", decimal_places: 5_i64,
            meta: serde_json::json!({"currency": "EUR"})
        })
        .await
        .unwrap();
    let refreshed = wallet.refresh().await.unwrap();
    assert!(Arc::ptr_eq(&wallet, &refreshed));
    assert!(Arc::ptr_eq(refreshed.record_state().unwrap(), &state));
    assert!(
        refreshed
            .record::<crate::support::models::TestWallet>()
            .is_some()
    );
    assert_eq!(wallet.name(), "database name");
    assert_eq!(wallet.decimal_places(), 5);
    assert_eq!(wallet.meta(), Some(serde_json::json!({"currency": "EUR"})));
    assert_eq!(
        exact(wallet.raw_original_balance()),
        "123456789012345678901234567890"
    );
    let pending = Arc::new(Wallet::default());
    pending
        .set_meta(Some(serde_json::json!({"pending": true})))
        .unwrap();
    assert!(Arc::ptr_eq(&pending.refresh().await.unwrap(), &pending));
    assert_eq!(pending.meta(), Some(serde_json::json!({"pending": true})));
}

#[laravel::test(app = crate::support::create_app)]
async fn query_mutations_respect_wallet_and_type_filters_and_soft_delete(
    _app: laravel::Application,
) {
    let user = UserFactory::create().await.unwrap();
    let other = UserFactory::create().await.unwrap();
    user.deposit(10).await.unwrap();
    user.deposit_with_options(3, None, false).await.unwrap();
    user.withdraw(1).await.unwrap();
    other.deposit(7).await.unwrap();
    let wallet = user.wallet().await.unwrap();
    assert_eq!(
        wallet
            .wallet_transactions()
            .await
            .unwrap()
            .where_type(TransactionType::Deposit)
            .where_confirmed(false)
            .update_confirmed(true)
            .await
            .unwrap(),
        1
    );
    assert_eq!(
        wallet.balance().await.unwrap(),
        "9",
        "bulk confirmation does not automatically recalculate balance"
    );
    assert_eq!(
        exact(
            wallet
                .wallet_transactions()
                .await
                .unwrap()
                .where_confirmed(true)
                .sum_amount()
                .await
                .unwrap()
        ),
        "12"
    );
    assert_eq!(
        wallet
            .wallet_transactions()
            .await
            .unwrap()
            .where_type(TransactionType::Withdraw)
            .delete()
            .await
            .unwrap(),
        1
    );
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
    assert_eq!(
        wallet
            .wallet_transactions()
            .await
            .unwrap()
            .get()
            .await
            .unwrap()
            .len(),
        2
    );
    assert_eq!(
        exact(
            wallet
                .wallet_transactions()
                .await
                .unwrap()
                .sum_amount()
                .await
                .unwrap()
        ),
        "13"
    );
    assert_eq!(
        other.transactions().await.unwrap().count().await.unwrap(),
        1
    );
    assert_eq!(other.balance_int().await.unwrap(), 7);
    let tables = laravel::resolve::<WalletTables>().await.unwrap();
    assert_eq!(
        laravel::db::table(tables.physical(&tables.transaction))
            .filter(col("type").eq("withdraw"))
            .filter(col("deleted_at").is_not_null())
            .count()
            .await
            .unwrap(),
        1
    );
}

#[laravel::test(app = crate::support::create_app)]
async fn refresh_balance_counts_only_confirmed_live_exact_amounts(_app: laravel::Application) {
    let user = UserFactory::create().await.unwrap();
    user.deposit("100000000000000000000000000000000000000")
        .await
        .unwrap();
    user.deposit_with_options(9, None, false).await.unwrap();
    user.withdraw(1).await.unwrap();
    let wallet = user.wallet().await.unwrap();
    let original_meta = wallet.meta();
    wallet
        .set_meta(Some(serde_json::json!({"dirty": "retained"})))
        .unwrap();
    let tables = laravel::resolve::<WalletTables>().await.unwrap();
    laravel::db::table(tables.physical(&tables.wallet))
        .filter(col("uuid").eq(wallet.uuid()))
        .update(values! {balance: "1"})
        .await
        .unwrap();
    assert!(wallet.refresh_balance().await.unwrap());
    assert_eq!(
        wallet.balance().await.unwrap(),
        "99999999999999999999999999999999999999"
    );
    assert_eq!(
        exact(wallet.raw_original_balance()),
        "99999999999999999999999999999999999999"
    );
    assert_eq!(
        wallet.meta(),
        Some(serde_json::json!({"dirty": "retained"}))
    );
    let retained_original_meta = match wallet.raw_original("meta") {
        Some(AttributeValue::Json(value)) => Some(value),
        _ => None,
    };
    assert_eq!(retained_original_meta, original_meta);
    assert!(wallet.refresh_balance().await.unwrap());
    assert_eq!(
        wallet
            .wallet_transactions()
            .await
            .unwrap()
            .where_confirmed(true)
            .delete()
            .await
            .unwrap(),
        2
    );
    assert!(wallet.refresh_balance().await.unwrap());
    assert_eq!(wallet.balance().await.unwrap(), "0");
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

#[laravel::test(app = crate::fractional_pending_checks::legacy_app)]
async fn empty_and_large_filtered_sums_remain_exact(_app: laravel::Application) {
    assert_eq!(exact(Transaction::query().sum_amount().await.unwrap()), "0");
    let user = UserFactory::create().await.unwrap();
    user.deposit("99999999999999999999999999999999999999")
        .await
        .unwrap();
    user.deposit(1).await.unwrap();
    user.withdraw(2).await.unwrap();
    assert_eq!(
        exact(
            user.transactions()
                .await
                .unwrap()
                .where_type(TransactionType::Deposit)
                .sum_amount()
                .await
                .unwrap()
        ),
        "100000000000000000000000000000000000000"
    );
    assert_eq!(
        exact(
            user.transactions()
                .await
                .unwrap()
                .sum_amount()
                .await
                .unwrap()
        ),
        "99999999999999999999999999999999999998"
    );
    let fractional = UserFactory::create().await.unwrap();
    fractional
        .deposit("0.12345678901234567890123456789")
        .await
        .unwrap();
    fractional
        .deposit("0.00000000000000000000000000001")
        .await
        .unwrap();
    assert_eq!(
        exact(
            fractional
                .transactions()
                .await
                .unwrap()
                .sum_amount()
                .await
                .unwrap()
        ),
        "0.1234567890123456789012345679"
    );
}
