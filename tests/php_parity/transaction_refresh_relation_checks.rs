//! Loaded transaction relations follow the actual persisted row when refreshed.
//! Supplemental, initially unregistered; no primary assertions are changed.
use crate::support::users::{User, UserFactory};
use jwallet::{config::WalletTables, records::AttributeValue, state::WalletKey};
use std::sync::Arc;

fn id(key: Option<WalletKey>) -> i64 {
    match key {
        Some(WalletKey::Integer(value)) => value,
        other => panic!("actual integer SQL key required: {other:?}"),
    }
}

#[laravel::test(app = crate::support::create_app)]
async fn refresh_replaces_loaded_wallet_and_payable_with_actual_new_foreign_rows(
    _app: laravel::Application,
) {
    let first = UserFactory::create().await.unwrap();
    let transaction = first.deposit(1).await.unwrap();
    let old_wallet = transaction.wallet().await.unwrap().unwrap();
    let old_payable = transaction.payable().await.unwrap().unwrap();
    assert!(transaction.relation_loaded("wallet"));
    assert!(transaction.relation_loaded("payable"));
    assert_eq!(
        old_payable.model_key(),
        Some(WalletKey::Integer(first.key()))
    );

    let second = UserFactory::create().await.unwrap();
    second.deposit(2).await.unwrap();
    let selected_wallet = second.wallet().await.unwrap();
    assert_ne!(old_wallet.key(), selected_wallet.key());
    assert_ne!(first.key(), second.key());
    let tables = laravel::resolve::<WalletTables>().await.unwrap();
    let changed = laravel::db::table(tables.physical(&tables.transaction))
        .filter(laravel::db::col("id").eq(id(transaction.key())))
        .update(laravel::db::values! {
            wallet_id: id(selected_wallet.key()),
            payable_id: second.key()
        })
        .await
        .unwrap();
    assert_eq!(changed, 1);

    jwallet::persistence::reload_transaction(&transaction)
        .await
        .unwrap();
    // Attribute refresh is independently ready before the relation assertions.
    assert_eq!(transaction.wallet_key(), selected_wallet.key());
    assert_eq!(
        transaction.payable_key(),
        Some(WalletKey::Integer(second.key()))
    );
    assert_eq!(transaction.amount(), "1");
    let wallet = transaction.wallet().await.unwrap().unwrap();
    let payable = transaction.payable().await.unwrap().unwrap();
    assert_eq!(wallet.key(), selected_wallet.key());
    assert_eq!(payable.model_key(), Some(WalletKey::Integer(second.key())));
    assert!(payable.as_any().is::<User>());
    assert!(!Arc::ptr_eq(&wallet, &old_wallet));
    assert!(!Arc::ptr_eq(&payable, &old_payable));
    assert!(transaction.relation_loaded("wallet"));
    assert!(transaction.relation_loaded("payable"));
    assert!(Arc::ptr_eq(
        &wallet,
        &transaction.wallet().await.unwrap().unwrap()
    ));
    assert!(Arc::ptr_eq(
        &payable,
        &transaction.payable().await.unwrap().unwrap()
    ));
}

#[laravel::test(app = crate::support::create_app)]
async fn refresh_reloads_cached_null_relations_after_restoring_actual_row_attributes(
    _app: laravel::Application,
) {
    let owner = UserFactory::create().await.unwrap();
    let transaction = owner.deposit(1).await.unwrap();
    let actual_wallet = owner.wallet().await.unwrap();
    let state = transaction.record_state().unwrap();
    // Change this instance only: the real SQL row retains its valid foreign keys.
    state.set_attribute("wallet_id", AttributeValue::Integer(999_999));
    state.set_attribute("payable_id", AttributeValue::Integer(999_999));
    assert!(transaction.wallet().await.unwrap().is_none());
    assert!(transaction.payable().await.unwrap().is_none());
    assert!(transaction.relation_loaded("wallet"));
    assert!(transaction.relation_loaded("payable"));

    jwallet::persistence::reload_transaction(&transaction)
        .await
        .unwrap();
    assert_eq!(transaction.wallet_key(), actual_wallet.key());
    assert_eq!(
        transaction.payable_key(),
        Some(WalletKey::Integer(owner.key()))
    );
    assert_eq!(transaction.amount(), "1");
    let wallet = transaction
        .wallet()
        .await
        .unwrap()
        .expect("refresh reloads the previously loaded-null wallet from the real row");
    let payable = transaction
        .payable()
        .await
        .unwrap()
        .expect("refresh reloads the previously loaded-null payable from the real row");
    assert_eq!(wallet.key(), actual_wallet.key());
    assert_eq!(payable.model_key(), Some(WalletKey::Integer(owner.key())));
    assert!(payable.as_any().is::<User>());
    assert!(transaction.relation_loaded("wallet"));
    assert!(transaction.relation_loaded("payable"));
    assert!(Arc::ptr_eq(
        &wallet,
        &transaction.wallet().await.unwrap().unwrap()
    ));
    assert!(Arc::ptr_eq(
        &payable,
        &transaction.payable().await.unwrap().unwrap()
    ));
}
