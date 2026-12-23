// Ported from bavix/laravel-wallet (MIT), commit 8d1b74ba3d24e98821fe4391633b7d910a91159a.
// Source: tests/Units/Domain/Issue1000StressTest.php and StressTestSetupTrait.php.
use super::commerce_support::*;
use crate::support::{
    fixture_inputs::begin_case,
    items::Item,
    models::{TestTransfer, TestWallet},
};
use jwallet::{
    cart::Cart,
    models::{Wallet, WalletTarget},
    product::Product,
    purchase::{PurchaseQuery, PurchaseQueryHandler, PurchaseService},
    records::AttributeValue,
    wallet::WalletService,
};
use serde_json::json;
use std::{
    any::Any,
    sync::{Arc, OnceLock},
};
#[laravel::test(app=crate::support::create_app)]
async fn test_issue1000_on_multiple_wallets_and_products(_app: laravel::Application) {
    let fixtures=begin_case("Bavix\\Wallet\\Test\\Units\\Domain\\Issue1000StressTest::test_issue1000_on_multiple_wallets_and_products").await.unwrap();
    let query_handler = laravel::resolve::<PurchaseQueryHandler>().await.unwrap();
    let legacy_purchase_service = laravel::resolve::<PurchaseService>().await.unwrap();
    for wallet_index in 0_i64..10 {
        let buyer = fixtures.buyer().await.unwrap();
        // The source helper returns Buyer after creating this named wallet.
        laravel::resolve::<WalletService>()
            .await
            .unwrap()
            .create_wallet(
                &buyer,
                vec![
                    (
                        "name".into(),
                        AttributeValue::Text(format!("Dollar {wallet_index}")),
                    ),
                    (
                        "meta".into(),
                        AttributeValue::Json(json!({"currency":"USD"})),
                    ),
                ],
            )
            .await
            .unwrap();
        let payment = buyer.wallet().await.unwrap();
        let products_count = 3 + wallet_index % 3;
        let products: Vec<OnceLock<Item>> = (0..products_count).map(|_| OnceLock::new()).collect();
        let receivings: Vec<OnceLock<Arc<Wallet>>> =
            (0..products_count).map(|_| OnceLock::new()).collect();
        let mut cart = (*laravel::resolve::<Cart<'static>>().await.unwrap()).clone();
        for product_index in 0..products_count {
            let product_slot = &products[usize::try_from(product_index).unwrap()];
            if product_slot
                .set(
                    fixtures
                        .item(Some(1), Some(100 + wallet_index * 10 + product_index))
                        .await
                        .unwrap(),
                )
                .is_err()
            {
                panic!("Rust stable product storage assigned twice");
            }
            let product = product_slot.get().expect("source actual Item fixture");
            let receiving = laravel::resolve::<WalletService>()
                .await
                .unwrap()
                .create_wallet(
                    product,
                    vec![
                        (
                            "name".into(),
                            AttributeValue::Text(format!("Dollar {wallet_index}-{product_index}")),
                        ),
                        (
                            "meta".into(),
                            AttributeValue::Json(json!({"currency":"USD"})),
                        ),
                    ],
                )
                .await
                .unwrap();
            let receiving_slot = &receivings[usize::try_from(product_index).unwrap()];
            if receiving_slot.set(receiving).is_err() {
                panic!("Rust stable receiving storage assigned twice");
            }
            cart = cart
                .with_item(
                    product,
                    1,
                    None,
                    Some(WalletTarget::Wallet(
                        receiving_slot
                            .get()
                            .expect("source created receiving wallet"),
                    )),
                )
                .unwrap();
        }
        let mut expected_transfer_by_receiving: Vec<(
            Option<jwallet::state::WalletKey>,
            &dyn Product,
            &Wallet,
        )> = Vec::new();
        let basket = cart.get_basket_dto().unwrap();
        let item_dtos = basket.items();
        for (_, item_dto) in &item_dtos {
            let product = item_dto.product();
            let receiving = item_dto.receiving();
            assert!((product as &dyn Any).is::<Item>());
            let receiving = match receiving {
                Some(WalletTarget::Wallet(wallet)) => *wallet,
                _ => panic!("source actual configured Wallet receiving assertion"),
            };
            assert!(receiving.record::<TestWallet>().is_some());
            let key = receiving.key();
            if let Some(entry) = expected_transfer_by_receiving
                .iter_mut()
                .find(|(existing, _, _)| existing == &key)
            {
                *entry = (key, product, receiving);
            } else {
                expected_transfer_by_receiving.push((key, product, receiving));
            }
        }
        payment
            .deposit(cart.get_total(&buyer).await.unwrap(), None, true)
            .await
            .unwrap();
        let transfers = pay_cart(&*payment, &cart).await.unwrap();
        assert_eq!(i64::try_from(transfers.len()).unwrap(), products_count);
        let mut transfer_by_to_id: Vec<(
            Option<jwallet::state::WalletKey>,
            Arc<jwallet::models::Transfer>,
        )> = Vec::new();
        for (_, transfer) in &transfers {
            assert!(transfer.record::<TestTransfer>().is_some());
            let key = transfer.to_key();
            if let Some(entry) = transfer_by_to_id
                .iter_mut()
                .find(|(existing, _)| existing == &key)
            {
                *entry = (key, Arc::clone(transfer));
            } else {
                transfer_by_to_id.push((key, Arc::clone(transfer)));
            }
        }
        for (receiving_id, product, receiving) in &expected_transfer_by_receiving {
            let without_receiving = query_handler
                .one(PurchaseQuery::create(&*payment, *product, false, None))
                .await
                .unwrap();
            assert!(without_receiving.is_none());
            let with_receiving = query_handler
                .one(PurchaseQuery::create(
                    &*payment,
                    *product,
                    false,
                    Some(WalletTarget::Wallet(receiving)),
                ))
                .await
                .unwrap();
            assert!(
                with_receiving
                    .as_ref()
                    .expect("source actual Transfer assertion")
                    .record::<TestTransfer>()
                    .is_some()
            );
            let expected = transfer_by_to_id
                .iter()
                .find(|(key, _)| key == receiving_id)
                .map(|(_, transfer)| transfer);
            assert!(
                expected
                    .expect("source actual Transfer assertion")
                    .record::<TestTransfer>()
                    .is_some()
            );
            assert_eq!(
                expected.expect("source transfer receiver").key(),
                with_receiving.expect("source transfer receiver").key()
            );
        }
        let legacy = legacy_purchase_service
            .already(&*payment, &cart.get_basket_dto().unwrap(), false)
            .await
            .unwrap();
        assert_eq!(i64::try_from(legacy.len()).unwrap(), products_count);
    }
    fixtures.finish().unwrap();
}
