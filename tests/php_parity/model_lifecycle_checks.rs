//! Real SQL soft-delete visibility and retained relation identity.
use crate::support::buyers::BuyerFactory;
use jwallet::{
    models::{Transfer, WalletTarget},
    state::WalletKey,
};
fn key(key: Option<WalletKey>) -> i64 {
    match key.unwrap() {
        WalletKey::Integer(id) => id,
        _ => panic!("integer SQL key"),
    }
}
#[laravel::test(app=crate::support::create_app)]
async fn deleting_unconfirmed_transaction_marks_sql_without_changing_balance(
    _app: laravel::Application,
) {
    let buyer = BuyerFactory::create().await.unwrap();
    let transaction = buyer.deposit_with_options(3, None, false).await.unwrap();
    assert!(transaction.delete().await.unwrap());
    assert_eq!(buyer.balance_int().await.unwrap(), 0);
    assert_eq!(
        laravel::db::table(jwallet::persistence::physical(&transaction.get_table()))
            .filter(laravel::db::col("id").eq(key(transaction.key())))
            .filter(laravel::db::col("deleted_at").is_not_null())
            .count()
            .await
            .unwrap(),
        1
    );
    assert!(transaction.deleted_at().is_some());
    assert_eq!(
        buyer
            .wallet()
            .await
            .unwrap()
            .wallet_transactions()
            .await
            .unwrap()
            .count()
            .await
            .unwrap(),
        0
    );
}
#[laravel::test(app=crate::support::create_app)]
async fn persisted_wallet_dates_survive_loading_the_configured_record(_app: laravel::Application) {
    let buyer = BuyerFactory::create().await.unwrap();
    buyer.deposit(1).await.unwrap();
    let wallet = buyer.wallet().await.unwrap();
    assert!(wallet.created_at().is_some());
    assert!(wallet.updated_at().is_some());
    let fresh = jwallet::persistence::find_wallet_by_id(wallet.key().as_ref())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(fresh.created_at(), wallet.created_at());
    // Regulator commits synchronize only balance on the retained object; the
    // repository update can advance SQL updated_at independently of that handle.
    let stored_updated = laravel::db::table(jwallet::persistence::physical(&wallet.get_table()))
        .filter(laravel::db::col("id").eq(key(wallet.key())))
        .select(["updated_at"])
        .first::<laravel::time::Timestamp>()
        .await
        .unwrap()
        .unwrap();
    assert_eq!(fresh.updated_at().unwrap().timestamp(), stored_updated);
}
#[laravel::test(app=crate::support::create_app)]
async fn lazy_transfer_relations_cache_the_actual_retained_handles(_app: laravel::Application) {
    let first = BuyerFactory::create().await.unwrap();
    let second = BuyerFactory::create().await.unwrap();
    let transfer = first.force_transfer(&second, 1).await.unwrap();
    let fresh = jwallet::persistence::transfer_by_id(transfer.key().as_ref())
        .await
        .unwrap()
        .unwrap();
    assert!(!fresh.relation_loaded("deposit"));
    let deposit = fresh.deposit().await.unwrap().unwrap();
    assert!(fresh.relation_loaded("deposit"));
    assert!(std::sync::Arc::ptr_eq(
        &deposit,
        &fresh.deposit().await.unwrap().unwrap()
    ));
    let from = fresh.from_wallet().await.unwrap().unwrap();
    assert!(std::sync::Arc::ptr_eq(
        &from,
        &fresh.from_wallet().await.unwrap().unwrap()
    ));
    let to = fresh.to_wallet().await.unwrap().unwrap();
    assert!(std::sync::Arc::ptr_eq(
        &to,
        &fresh.to_wallet().await.unwrap().unwrap()
    ));
    let withdraw = fresh.withdraw().await.unwrap().unwrap();
    assert!(std::sync::Arc::ptr_eq(
        &withdraw,
        &fresh.withdraw().await.unwrap().unwrap()
    ));
}
#[laravel::test(app=crate::support::create_app)]
async fn refreshing_transfer_reloads_relations_that_were_already_loaded(
    _app: laravel::Application,
) {
    let first = BuyerFactory::create().await.unwrap();
    let second = BuyerFactory::create().await.unwrap();
    let third = BuyerFactory::create().await.unwrap();
    let transfer = first.force_transfer(&second, 1).await.unwrap();
    let old = transfer.to_wallet().await.unwrap().unwrap();
    let replacement = laravel::resolve::<dyn jwallet::cast::WalletCast>()
        .await
        .unwrap()
        .get_wallet(WalletTarget::Holder(&third), true)
        .await
        .unwrap();
    laravel::db::table(jwallet::persistence::physical(&transfer.get_table()))
        .filter(laravel::db::col("id").eq(key(transfer.key())))
        .update(laravel::db::values! {to_id:key(replacement.key())})
        .await
        .unwrap();
    let refreshed = transfer.refresh().await.unwrap();
    assert!(std::sync::Arc::ptr_eq(&transfer, &refreshed));
    assert!(refreshed.relation_loaded("to"));
    let actual = refreshed.to_wallet().await.unwrap().unwrap();
    assert_eq!(actual.key(), replacement.key());
    assert_ne!(actual.key(), old.key());
    assert!(
        Transfer::query()
            .where_to_id(replacement.key())
            .count()
            .await
            .unwrap()
            > 0
    );
}

#[laravel::test(app=crate::support::create_app)]
async fn integrity_invalid_ledger_states_are_rejected(_app: laravel::Application) {
    let first = BuyerFactory::create().await.unwrap();
    let second = BuyerFactory::create().await.unwrap();
    let transfer = first.force_transfer(&second, 1).await.unwrap();
    let transaction = transfer.deposit().await.unwrap().unwrap();
    let transfers = jwallet::persistence::physical(&transfer.get_table());
    let transactions = jwallet::persistence::physical(&transaction.get_table());
    for (table, field) in [
        (transactions.as_str(), "type"),
        (transfers.as_str(), "status"),
        (transfers.as_str(), "status_last"),
    ] {
        let result = laravel::db::table(table)
            .update(laravel::db::Values::new().set(field, "unexpected"))
            .await;
        assert!(result.is_err(), "{field} accepted an invalid state");
    }
}

#[laravel::test(app=crate::support::create_app)]
async fn integrity_stale_transfer_delete_preserves_both_legs(_app: laravel::Application) {
    let first = BuyerFactory::create().await.unwrap();
    let second = BuyerFactory::create().await.unwrap();
    let transfer = first.force_transfer(&second, 13).await.unwrap();
    let deposit = transfer.deposit().await.unwrap().unwrap();
    let withdraw = transfer.withdraw().await.unwrap().unwrap();
    let table = jwallet::persistence::physical(&transfer.get_table());
    assert_eq!(
        laravel::db::table(table.as_str())
            .filter(laravel::db::col("id").eq(key(transfer.key())))
            .update(laravel::db::values! {deposit_id:key(withdraw.key())})
            .await
            .unwrap(),
        1
    );
    assert!(!transfer.delete().await.unwrap());
    assert!(deposit.confirmed() && withdraw.confirmed());
    assert_eq!(first.balance_int().await.unwrap(), -13);
    assert_eq!(second.balance_int().await.unwrap(), 13);
    assert_eq!(
        laravel::db::table(table.as_str())
            .filter(laravel::db::col("deleted_at").is_null())
            .count()
            .await
            .unwrap(),
        1
    );
}
