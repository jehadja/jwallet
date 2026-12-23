// Ported from bavix/laravel-wallet (MIT), commit 8d1b74ba3d24e98821fe4391633b7d910a91159a.
// Source: tests/Units/Domain/MultiWalletGiftTest.php.
use super::commerce_support::*;
use crate::support::{fixture_inputs::begin_case, php_wallet_key_int, user_multi::UserMulti};
use jwallet::{
    MinorAmount,
    models::WalletTarget,
    product::Product,
    purchase::{PurchaseQuery, PurchaseQueryHandler},
    records::AttributeValue,
    transfer::TransferStatus,
};
#[laravel::test(app=crate::support::create_app)]
async fn test_gift_wallet_to_user(_app: laravel::Application) {
    let fixtures = begin_case(
        "Bavix\\Wallet\\Test\\Units\\Domain\\MultiWalletGiftTest::test_gift_wallet_to_user",
    )
    .await
    .unwrap();
    let first = fixtures.user_multi().await.unwrap();
    let second = fixtures.user_multi().await.unwrap();
    assert!(first.get_wallet("gifter").await.unwrap().is_none());
    first.deposit(1).await.unwrap();
    second.deposit(2).await.unwrap();
    let wallet = first
        .create_wallet(vec![
            ("name".into(), AttributeValue::Text("Gift".into())),
            ("slug".into(), AttributeValue::Text("gifter".into())),
        ])
        .await
        .unwrap();
    require_wallet(&wallet);
    require_wallet(&first.wallet().await.unwrap());
    assert_ne!(
        php_wallet_key_int(first.wallet().await.unwrap().key()),
        php_wallet_key_int(wallet.key())
    );
    let item = fixtures.item(None, None).await.unwrap();
    let transaction = wallet
        .deposit(item.amount_product(&*wallet).await.unwrap(), None, true)
        .await
        .unwrap();
    assert_eq!(
        transaction.amount_int(),
        wallet.balance_int().await.unwrap()
    );
    assert_eq!(
        item.amount_product(&*wallet).await.unwrap(),
        MinorAmount::Integer(wallet.balance_int().await.unwrap())
    );
    require_transaction(&transaction);
    let transfer = wallet
        .gift(WalletTarget::Holder(&second), &item, false)
        .await
        .unwrap();
    require_transfer(&transfer);
    assert_eq!(wallet.balance_int().await.unwrap(), 0);
    assert_eq!(first.balance_int().await.unwrap(), 1);
    assert_eq!(second.balance_int().await.unwrap(), 2);
    assert_eq!(transfer.status(), TransferStatus::Gift);
    let holder_key = transfer
        .withdraw()
        .await
        .unwrap()
        .expect("source withdraw")
        .wallet()
        .await
        .unwrap()
        .expect("source wallet")
        .holder()
        .await
        .unwrap()
        .expect("source holder")
        .holder_ref()
        .key
        .clone();
    assert_eq!(first.key(), php_wallet_key_int(holder_key));
    assert!(
        transfer
            .withdraw()
            .await
            .unwrap()
            .expect("source withdraw")
            .wallet()
            .await
            .unwrap()
            .expect("source wallet")
            .holder()
            .await
            .unwrap()
            .expect("source holder")
            .as_ref()
            .as_any()
            .is::<UserMulti>()
    );
    assert_eq!(
        php_wallet_key_int(wallet.key()),
        php_wallet_key_int(
            transfer
                .withdraw()
                .await
                .unwrap()
                .expect("source withdraw")
                .wallet()
                .await
                .unwrap()
                .expect("source wallet")
                .key()
        )
    );
    require_wallet(
        &transfer
            .withdraw()
            .await
            .unwrap()
            .expect("source withdraw")
            .wallet()
            .await
            .unwrap()
            .expect("source wallet"),
    );
    assert_eq!(
        second.key(),
        php_wallet_key_int(
            transfer
                .from_wallet()
                .await
                .unwrap()
                .expect("source from")
                .holder_key()
        )
    );
    assert!(
        transfer
            .from_wallet()
            .await
            .unwrap()
            .expect("source from")
            .holder()
            .await
            .unwrap()
            .expect("source holder")
            .as_ref()
            .as_any()
            .is::<UserMulti>()
    );
    assert!(
        laravel::resolve::<PurchaseQueryHandler>()
            .await
            .unwrap()
            .one(PurchaseQuery::create(&*wallet, &item, false, None))
            .await
            .unwrap()
            .is_none()
    );
    assert!(
        laravel::resolve::<PurchaseQueryHandler>()
            .await
            .unwrap()
            .one(PurchaseQuery::create(
                &*first.wallet().await.unwrap(),
                &item,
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
                &item,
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
            .one(PurchaseQuery::create(&*wallet, &item, true, None))
            .await
            .unwrap()
            .is_none()
    );
    assert!(
        laravel::resolve::<PurchaseQueryHandler>()
            .await
            .unwrap()
            .one(PurchaseQuery::create(
                &*first.wallet().await.unwrap(),
                &item,
                true,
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
                &item,
                true,
                None
            ))
            .await
            .unwrap()
            .is_some()
    );
    fixtures.finish().unwrap();
}
