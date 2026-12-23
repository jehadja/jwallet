// Ported from bavix/laravel-wallet (MIT), commit 8d1b74ba3d24e98821fe4391633b7d910a91159a.
// Source: tests/Units/Domain/CartReceivingTest.php.
use super::commerce_support::*;
use crate::support::{fixture_inputs::begin_case, php_int};
use jwallet::{
    Error,
    cart::Cart,
    models::{ModelOwner, Wallet, WalletTarget},
    purchase::{PurchaseQuery, PurchaseQueryHandler, PurchaseService},
    records::AttributeValue,
    transfer::TransferStatus,
    wallet::WalletService,
};
use serde_json::json;
use std::sync::{Arc, OnceLock};
async fn dollar_wallet(owner: &dyn ModelOwner) -> Result<Arc<Wallet>, Error> {
    laravel::resolve::<WalletService>()
        .await
        .map_err(Error::from_framework_transport)?
        .create_wallet(
            owner,
            vec![
                ("name".into(), AttributeValue::Text("Dollar".into())),
                (
                    "meta".into(),
                    AttributeValue::Json(json!({"currency":"USD"})),
                ),
            ],
        )
        .await
}

#[laravel::test(app=crate::support::create_app)]
async fn test_cart_meta(_app: laravel::Application) {
    let fixtures =
        begin_case("Bavix\\Wallet\\Test\\Units\\Domain\\CartReceivingTest::test_cart_meta")
            .await
            .unwrap();
    let buyer = fixtures.buyer().await.unwrap();
    let product = fixtures.item_meta(Some(1), None).await.unwrap();
    let expected = "pay";
    let payment = dollar_wallet(&buyer).await.unwrap();
    let receiving = dollar_wallet(&product).await.unwrap();
    let cart = laravel::resolve::<Cart<'static>>()
        .await
        .unwrap()
        .with_item(&product, 1, None, Some(WalletTarget::Wallet(&receiving)))
        .unwrap()
        .with_meta(json!({"type":expected}))
        .unwrap();
    let amount = cart.get_total(&buyer).await.unwrap();
    assert_eq!(buyer.balance_int().await.unwrap(), 0);
    require_transaction(&payment.deposit(amount.clone(), None, true).await.unwrap());
    let transfers = pay_cart(&*payment, &cart).await.unwrap();
    assert_eq!(transfers.len(), 1);
    let transfer = &transfers.first().expect("source current transfer").1;
    let transactions = [
        transfer
            .deposit()
            .await
            .unwrap()
            .expect("source deposit relation"),
        transfer
            .withdraw()
            .await
            .unwrap()
            .expect("source withdraw relation"),
    ];
    for transaction in transactions {
        let meta = transaction.meta().expect("source nonnull metadata");
        assert_eq!(meta["price"], json!(product.record.price));
        assert_eq!(meta["name"], json!(product.record.name));
        assert_eq!(meta["type"], json!(expected));
    }
    assert_eq!(php_int(&amount), receiving.balance_int().await.unwrap());
    assert_eq!(receiving.currency(), "USD");
    assert_eq!(payment.balance_int().await.unwrap(), 0);
    assert_eq!(payment.currency(), "USD");
    fixtures.finish().unwrap();
}

#[laravel::test(app=crate::support::create_app)]
async fn test_pay(_app: laravel::Application) {
    let fixtures = begin_case("Bavix\\Wallet\\Test\\Units\\Domain\\CartReceivingTest::test_pay")
        .await
        .unwrap();
    let buyer = fixtures.buyer().await.unwrap();
    let mut products = Vec::new();
    for _ in 0..10 {
        products.push(fixtures.item(Some(1), None).await.unwrap());
    }
    // Stable owned handles preserve the source's interleaved create-wallet/withItem order.
    let receiving_slots: Vec<OnceLock<Arc<Wallet>>> =
        (0..products.len()).map(|_| OnceLock::new()).collect();
    let mut cart = (*laravel::resolve::<Cart<'static>>().await.unwrap()).clone();
    for (product, slot) in products.iter().zip(&receiving_slots) {
        assert!(
            slot.set(dollar_wallet(product).await.unwrap()).is_ok(),
            "one source receiving wallet per product"
        );
        let receiving = slot.get().expect("actual source-created receiving wallet");
        cart = cart
            .with_item(
                product,
                1,
                Some(1.into()),
                Some(WalletTarget::Wallet(receiving)),
            )
            .unwrap();
    }
    assert_eq!(cart.get_items().unwrap().len(), 10);
    for product in cart.get_items().unwrap() {
        let receiving = laravel::resolve::<WalletService>()
            .await
            .unwrap()
            .get_wallet(product, "dollar")
            .await
            .unwrap();
        let observed = match receiving {
            Some(wallet) => Some(wallet.balance_int().await.unwrap()),
            None => None,
        };
        assert_eq!(observed, Some(0));
    }
    let payment = dollar_wallet(&buyer).await.unwrap();
    payment
        .deposit(cart.get_total(&buyer).await.unwrap(), None, true)
        .await
        .unwrap();
    assert_eq!(payment.balance_int().await.unwrap(), 10);
    let transfers = pay_cart(&*payment, &cart).await.unwrap();
    assert_eq!(i64::try_from(transfers.len()).unwrap(), cart.count());
    assert!(
        !laravel::resolve::<PurchaseService>()
            .await
            .unwrap()
            .already(&*payment, &cart.get_basket_dto().unwrap(), false)
            .await
            .unwrap()
            .is_empty()
    );
    assert_eq!(payment.balance_int().await.unwrap(), 0);
    for (_, transfer) in &transfers {
        assert_eq!(transfer.status(), TransferStatus::Paid);
        assert!(transfer.status_last().is_none());
    }
    for product in cart.get_items().unwrap() {
        let receiving = laravel::resolve::<WalletService>()
            .await
            .unwrap()
            .get_wallet(product, "dollar")
            .await
            .unwrap();
        let observed = match receiving {
            Some(wallet) => Some(wallet.balance_int().await.unwrap()),
            None => None,
        };
        assert_eq!(observed, Some(1));
    }
    assert!(refund_cart(&*payment, &cart).await.unwrap());
    for (_, transfer) in &transfers {
        transfer.refresh().await.unwrap();
        assert_eq!(transfer.status(), TransferStatus::Refund);
        assert_eq!(transfer.status_last(), Some(TransferStatus::Paid));
    }
    assert_eq!(payment.balance_int().await.unwrap(), 10);
    fixtures.finish().unwrap();
}

#[laravel::test(app=crate::support::create_app)]
async fn test_issue1000_purchase_query_with_receiving_wallet(_app: laravel::Application) {
    let fixtures=begin_case("Bavix\\Wallet\\Test\\Units\\Domain\\CartReceivingTest::test_issue1000_purchase_query_with_receiving_wallet").await.unwrap();
    let buyer = fixtures.buyer().await.unwrap();
    let product = fixtures.item(Some(1), Some(100)).await.unwrap();
    let payment = dollar_wallet(&buyer).await.unwrap();
    let receiving = dollar_wallet(&product).await.unwrap();
    let cart = laravel::resolve::<Cart<'static>>()
        .await
        .unwrap()
        .with_item(&product, 1, None, Some(WalletTarget::Wallet(&receiving)))
        .unwrap();
    payment
        .deposit(cart.get_total(&buyer).await.unwrap(), None, true)
        .await
        .unwrap();
    let transfers = pay_cart(&*payment, &cart).await.unwrap();
    assert_eq!(transfers.len(), 1);
    let handler = laravel::resolve::<PurchaseQueryHandler>().await.unwrap();
    let without_receiving = handler
        .one(PurchaseQuery::create(&*payment, &product, false, None))
        .await
        .unwrap();
    assert!(without_receiving.is_none());
    let with_receiving = handler
        .one(PurchaseQuery::create(
            &*payment,
            &product,
            false,
            Some(WalletTarget::Wallet(&receiving)),
        ))
        .await
        .unwrap();
    require_transfer(with_receiving.as_ref().expect("source actual Transfer"));
    let first_transfer = &transfers.first().expect("source reset transfer").1;
    require_transfer(first_transfer);
    assert_eq!(
        first_transfer.key(),
        with_receiving.expect("source transfer receiver").key()
    );
    fixtures.finish().unwrap();
}

#[laravel::test(app=crate::support::create_app)]
async fn test_issue1000_legacy_purchase_service_with_receiving_wallet(_app: laravel::Application) {
    let fixtures=begin_case("Bavix\\Wallet\\Test\\Units\\Domain\\CartReceivingTest::test_issue1000_legacy_purchase_service_with_receiving_wallet").await.unwrap();
    let buyer = fixtures.buyer().await.unwrap();
    let product = fixtures.item(Some(1), Some(100)).await.unwrap();
    let payment = dollar_wallet(&buyer).await.unwrap();
    let receiving = dollar_wallet(&product).await.unwrap();
    let cart = laravel::resolve::<Cart<'static>>()
        .await
        .unwrap()
        .with_item(&product, 1, None, Some(WalletTarget::Wallet(&receiving)))
        .unwrap();
    payment
        .deposit(cart.get_total(&buyer).await.unwrap(), None, true)
        .await
        .unwrap();
    let transfers = pay_cart(&*payment, &cart).await.unwrap();
    assert_eq!(transfers.len(), 1);
    let legacy = laravel::resolve::<PurchaseService>()
        .await
        .unwrap()
        .already(&*payment, &cart.get_basket_dto().unwrap(), false)
        .await
        .unwrap();
    assert_eq!(legacy.len(), 1);
    let first_transfer = &transfers.first().expect("source reset transfer").1;
    let legacy_transfer = legacy.first().expect("source reset legacy transfer");
    require_transfer(first_transfer);
    require_transfer(legacy_transfer);
    assert_eq!(first_transfer.key(), legacy_transfer.key());
    fixtures.finish().unwrap();
}

#[laravel::test(app=crate::support::create_app)]
async fn test_issue1000_legacy_purchase_service_skips_when_wallet_transfers_exhausted(
    _app: laravel::Application,
) {
    let fixtures=begin_case("Bavix\\Wallet\\Test\\Units\\Domain\\CartReceivingTest::test_issue1000_legacy_purchase_service_skips_when_wallet_transfers_exhausted").await.unwrap();
    let buyer = fixtures.buyer().await.unwrap();
    let product = fixtures.item(Some(2), Some(100)).await.unwrap();
    let payment = dollar_wallet(&buyer).await.unwrap();
    let receiving = dollar_wallet(&product).await.unwrap();
    let cart = laravel::resolve::<Cart<'static>>()
        .await
        .unwrap()
        .with_item(&product, 1, None, Some(WalletTarget::Wallet(&receiving)))
        .unwrap();
    payment
        .deposit(cart.get_total(&buyer).await.unwrap(), None, true)
        .await
        .unwrap();
    let transfers = pay_cart(&*payment, &cart).await.unwrap();
    assert_eq!(transfers.len(), 1);
    let legacy_cart = laravel::resolve::<Cart<'static>>()
        .await
        .unwrap()
        .with_item(&product, 2, None, Some(WalletTarget::Wallet(&receiving)))
        .unwrap();
    let legacy = laravel::resolve::<PurchaseService>()
        .await
        .unwrap()
        .already(&*payment, &legacy_cart.get_basket_dto().unwrap(), false)
        .await
        .unwrap();
    assert_eq!(legacy.len(), 1);
    fixtures.finish().unwrap();
}

#[laravel::test(app=crate::support::create_app)]
async fn test_purchase_query_fallback_to_transfers_when_ledger_missing(_app: laravel::Application) {
    let fixtures=begin_case("Bavix\\Wallet\\Test\\Units\\Domain\\CartReceivingTest::test_purchase_query_fallback_to_transfers_when_ledger_missing").await.unwrap();
    let buyer = fixtures.buyer().await.unwrap();
    let product = fixtures.item(Some(1), Some(100)).await.unwrap();
    let payment = dollar_wallet(&buyer).await.unwrap();
    let receiving = dollar_wallet(&product).await.unwrap();
    let cart = laravel::resolve::<Cart<'static>>()
        .await
        .unwrap()
        .with_item(&product, 1, None, Some(WalletTarget::Wallet(&receiving)))
        .unwrap();
    payment
        .deposit(cart.get_total(&buyer).await.unwrap(), None, true)
        .await
        .unwrap();
    let transfers = pay_cart(&*payment, &cart).await.unwrap();
    assert_eq!(transfers.len(), 1);
    let first_transfer = &transfers.first().expect("source reset transfer").1;
    require_transfer(first_transfer);
    let purchase_table = laravel::resolve::<jwallet::config::WalletConfigure>()
        .await
        .unwrap()
        .purchase_table()
        .unwrap();
    crate::support::delete_purchase_transfer(&purchase_table, first_transfer.key().as_ref())
        .await
        .unwrap();
    let query_handler = laravel::resolve::<PurchaseQueryHandler>().await.unwrap();
    let matched = query_handler
        .one(PurchaseQuery::create(
            &*payment,
            &product,
            false,
            Some(WalletTarget::Wallet(&receiving)),
        ))
        .await
        .unwrap();
    require_transfer(matched.as_ref().expect("source actual Transfer"));
    assert_eq!(
        first_transfer.key(),
        matched.expect("source transfer receiver").key()
    );
    fixtures.finish().unwrap();
}

#[laravel::test(app=crate::support::create_app)]
async fn test_refund_succeeds_when_purchase_ledger_record_missing(_app: laravel::Application) {
    let fixtures=begin_case("Bavix\\Wallet\\Test\\Units\\Domain\\CartReceivingTest::test_refund_succeeds_when_purchase_ledger_record_missing").await.unwrap();
    let buyer = fixtures.buyer().await.unwrap();
    let product = fixtures.item(Some(1), Some(100)).await.unwrap();
    let cart = laravel::resolve::<Cart<'static>>()
        .await
        .unwrap()
        .with_item(&product, 1, None, None)
        .unwrap();
    buyer
        .deposit(cart.get_total(&buyer).await.unwrap())
        .await
        .unwrap();
    let transfers = pay_cart(&buyer, &cart).await.unwrap();
    assert_eq!(transfers.len(), 1);
    let first_transfer = &transfers.first().expect("source reset transfer").1;
    require_transfer(first_transfer);
    let purchase_table = laravel::resolve::<jwallet::config::WalletConfigure>()
        .await
        .unwrap()
        .purchase_table()
        .unwrap();
    crate::support::delete_purchase_transfer(&purchase_table, first_transfer.key().as_ref())
        .await
        .unwrap();
    assert!(refund_cart(&buyer, &cart).await.unwrap());
    first_transfer.refresh().await.unwrap();
    assert_eq!(first_transfer.status(), TransferStatus::Refund);
    assert_eq!(first_transfer.status_last(), Some(TransferStatus::Paid));
    fixtures.finish().unwrap();
}
