// Ported from bavix/laravel-wallet (MIT), commit 8d1b74ba3d24e98821fe4391633b7d910a91159a.
// Source: tests/Units/Domain/GiftTest.php.
use super::commerce_support::*;
use crate::support::fixture_inputs::begin_case;
use jwallet::{
    MinorAmount,
    models::WalletTarget,
    product::Product,
    purchase::{PurchaseQuery, PurchaseQueryHandler},
    transfer::TransferStatus,
};

#[laravel::test(app=crate::support::create_app)]
async fn test_gift(_app: laravel::Application) {
    let fixtures = begin_case("Bavix\\Wallet\\Test\\Units\\Domain\\GiftTest::test_gift")
        .await
        .unwrap();
    let first = fixtures.buyer().await.unwrap();
    let second = fixtures.buyer().await.unwrap();
    let product = fixtures.item(Some(1), None).await.unwrap();
    assert_eq!(first.balance_int().await.unwrap(), 0);
    assert_eq!(second.balance_int().await.unwrap(), 0);
    first
        .deposit(product.amount_product(&first).await.unwrap())
        .await
        .unwrap();
    assert_eq!(
        MinorAmount::Integer(first.balance_int().await.unwrap()),
        product.amount_product(&first).await.unwrap()
    );
    let transfer = first
        .wallet()
        .await
        .unwrap()
        .gift(WalletTarget::Holder(&second), &product, false)
        .await
        .unwrap();
    assert_eq!(first.balance_int().await.unwrap(), 0);
    assert_eq!(second.balance_int().await.unwrap(), 0);
    assert!(
        laravel::resolve::<PurchaseQueryHandler>()
            .await
            .unwrap()
            .one(PurchaseQuery::create(&first, &product, true, None))
            .await
            .unwrap()
            .is_none()
    );
    assert!(
        laravel::resolve::<PurchaseQueryHandler>()
            .await
            .unwrap()
            .one(PurchaseQuery::create(&second, &product, true, None))
            .await
            .unwrap()
            .is_some()
    );
    assert!(
        laravel::resolve::<PurchaseQueryHandler>()
            .await
            .unwrap()
            .one(PurchaseQuery::create(
                &*second.wallet().await.unwrap(),
                &product,
                false,
                None
            ))
            .await
            .unwrap()
            .is_none()
    );
    assert!(
        laravel::resolve::<PurchaseQueryHandler>()
            .await
            .unwrap()
            .one(PurchaseQuery::create(
                &*second.wallet().await.unwrap(),
                &product,
                true,
                None
            ))
            .await
            .unwrap()
            .is_some()
    );
    assert_eq!(transfer.status(), TransferStatus::Gift);
    fixtures.finish().unwrap();
}
#[laravel::test(app=crate::support::create_app)]
async fn test_refund(_app: laravel::Application) {
    let fixtures = begin_case("Bavix\\Wallet\\Test\\Units\\Domain\\GiftTest::test_refund")
        .await
        .unwrap();
    let first = fixtures.buyer().await.unwrap();
    let second = fixtures.buyer().await.unwrap();
    let product = fixtures.item(Some(1), None).await.unwrap();
    assert_eq!(first.balance_int().await.unwrap(), 0);
    assert_eq!(second.balance_int().await.unwrap(), 0);
    first
        .deposit(product.amount_product(&first).await.unwrap())
        .await
        .unwrap();
    assert_eq!(
        MinorAmount::Integer(first.balance_int().await.unwrap()),
        product.amount_product(&first).await.unwrap()
    );
    let transfer = first
        .wallet()
        .await
        .unwrap()
        .gift(WalletTarget::Holder(&second), &product, false)
        .await
        .unwrap();
    assert_eq!(first.balance_int().await.unwrap(), 0);
    assert_eq!(second.balance_int().await.unwrap(), 0);
    assert_eq!(transfer.status(), TransferStatus::Gift);
    assert!(
        !safe_refund(&*second.wallet().await.unwrap(), &product, false, false)
            .await
            .unwrap()
    );
    assert!(
        refund_gift(&*second.wallet().await.unwrap(), &product, false)
            .await
            .unwrap()
    );
    assert_eq!(
        MinorAmount::Integer(first.balance_int().await.unwrap()),
        product.amount_product(&first).await.unwrap()
    );
    assert_eq!(second.balance_int().await.unwrap(), 0);
    assert!(
        second
            .wallet()
            .await
            .unwrap()
            .safe_gift(WalletTarget::Holder(&first), &product, false)
            .await
            .unwrap()
            .is_none()
    );
    let transfer = second
        .wallet()
        .await
        .unwrap()
        .force_gift(WalletTarget::Holder(&first), &product)
        .await
        .unwrap();
    require_transfer(&transfer);
    assert_eq!(transfer.status(), TransferStatus::Gift);
    assert_eq!(
        second.balance_int().await.unwrap(),
        -native_item_amount(product.amount_product(&second).await.unwrap())
    );
    second
        .deposit(-second.balance_int().await.unwrap())
        .await
        .unwrap();
    assert_eq!(second.balance_int().await.unwrap(), 0);
    first
        .withdraw(product.amount_product(&first).await.unwrap())
        .await
        .unwrap();
    assert_eq!(first.balance_int().await.unwrap(), 0);
    withdraw(&product, balance(&product).await.unwrap())
        .await
        .unwrap();
    assert_eq!(balance_int(&product).await.unwrap(), 0);
    assert!(!safe_refund_gift(&first, &product, false).await.unwrap());
    assert!(force_refund_gift(&first, &product).await.unwrap());
    assert_eq!(
        balance_int(&product).await.unwrap(),
        -native_item_amount(product.amount_product(&second).await.unwrap())
    );
    assert_eq!(
        MinorAmount::Integer(second.balance_int().await.unwrap()),
        product.amount_product(&second).await.unwrap()
    );
    second
        .withdraw(second.balance().await.unwrap())
        .await
        .unwrap();
    assert_eq!(second.balance_int().await.unwrap(), 0);
    fixtures.finish().unwrap();
}
#[laravel::test(app=crate::support::create_app)]
async fn test_gift_fallback_to_transfers_when_ledger_missing(_app: laravel::Application) {
    let fixtures=begin_case("Bavix\\Wallet\\Test\\Units\\Domain\\GiftTest::test_gift_fallback_to_transfers_when_ledger_missing").await.unwrap();
    let first = fixtures.buyer().await.unwrap();
    let second = fixtures.buyer().await.unwrap();
    let product = fixtures.item(Some(1), None).await.unwrap();
    first
        .deposit(product.amount_product(&first).await.unwrap())
        .await
        .unwrap();
    let transfer = first
        .wallet()
        .await
        .unwrap()
        .gift(WalletTarget::Holder(&second), &product, false)
        .await
        .unwrap();
    let purchase_table = laravel::resolve::<jwallet::config::WalletConfigure>()
        .await
        .unwrap()
        .purchase_table()
        .unwrap();
    crate::support::delete_purchase_transfer(&purchase_table, transfer.key().as_ref())
        .await
        .unwrap();
    let matched = laravel::resolve::<PurchaseQueryHandler>()
        .await
        .unwrap()
        .one(PurchaseQuery::create(&second, &product, true, None))
        .await
        .unwrap();
    require_transfer(matched.as_ref().expect("source assertNotNull"));
    assert_eq!(
        transfer.key(),
        matched.expect("source transfer receiver").key()
    );
    fixtures.finish().unwrap();
}
