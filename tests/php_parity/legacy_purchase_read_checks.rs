//! Legacy purchase reads never materialize an unfunded customer's pending wallet.
use crate::support::{buyers::BuyerFactory, items::ItemFactory};
use jwallet::{
    cart::Cart, cast::WalletCast, config::WalletTables, models::WalletTarget,
    purchase::PurchaseService,
};
#[laravel::test(app=crate::support::create_app)]
async fn empty_legacy_lookup_keeps_customer_wallet_unsaved(_app: laravel::Application) {
    let buyer = BuyerFactory::create().await.unwrap();
    let item = ItemFactory::create("read only purchase", 10, 1)
        .await
        .unwrap();
    let pending = buyer.wallet().await.unwrap();
    assert!(!pending.exists());
    let uuid = pending.uuid();
    laravel::resolve::<dyn WalletCast>()
        .await
        .unwrap()
        .get_wallet(WalletTarget::Holder(&item), true)
        .await
        .unwrap();
    let tables = laravel::resolve::<WalletTables>().await.unwrap();
    assert_eq!(
        laravel::db::table(tables.physical(&tables.wallet))
            .count()
            .await
            .unwrap(),
        1
    );
    let cart = laravel::resolve::<Cart<'static>>()
        .await
        .unwrap()
        .with_item(&item, 1, None, None)
        .unwrap();
    let basket = cart.get_basket_dto().unwrap();
    let transfers = laravel::resolve::<PurchaseService>()
        .await
        .unwrap()
        .already(&buyer, &basket, false)
        .await
        .unwrap();
    assert!(transfers.is_empty());
    assert!(!pending.exists());
    assert_eq!(buyer.wallet().await.unwrap().uuid(), uuid);
    assert_eq!(
        laravel::db::table(tables.physical(&tables.wallet))
            .count()
            .await
            .unwrap(),
        1
    );
}
