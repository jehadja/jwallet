// Ported from bavix/laravel-wallet (MIT), commit 8d1b74ba3d24e98821fe4391633b7d910a91159a.
// Source: tests/Units/Domain/EagerLoadingTest.php.

#[laravel::test(app=crate::support::create_app)]
async fn test_transfer_transactions(_app: laravel::Application) {
    let fixtures = crate::support::fixture_inputs::begin_case(
        "Bavix\\Wallet\\Test\\Units\\Domain\\EagerLoadingTest::test_transfer_transactions",
    )
    .await
    .unwrap();
    let user1 = fixtures.buyer().await.unwrap();
    let user2 = fixtures.buyer().await.unwrap();
    user1.deposit(1000).await.unwrap();
    assert_eq!(user1.balance_int().await.unwrap(), 1000);
    let transfer = user1.transfer(&user2, 500).await.unwrap();
    assert!(transfer.relation_loaded("withdraw"));
    assert!(transfer.relation_loaded("deposit"));
    assert!(transfer.relation_loaded("from"));
    assert!(transfer.relation_loaded("to"));
    assert!(
        user1
            .wallet()
            .await
            .unwrap()
            .is_same(transfer.from_wallet().await.unwrap().as_deref())
    );
    assert!(
        user2
            .wallet()
            .await
            .unwrap()
            .is_same(transfer.to_wallet().await.unwrap().as_deref())
    );
    fixtures.finish().unwrap();
}

#[laravel::test(app=crate::support::create_app)]
async fn test_uuid_duplicate(_app: laravel::Application) {
    let fixtures = crate::support::fixture_inputs::begin_case(
        "Bavix\\Wallet\\Test\\Units\\Domain\\EagerLoadingTest::test_uuid_duplicate",
    )
    .await
    .unwrap();
    let mut expected = Vec::new();
    let mut buyer_times = Vec::new();
    for _ in 0..10 {
        buyer_times.push(fixtures.buyer().await.unwrap());
    }
    for buyer_time in &buyer_times {
        assert!(buyer_time.wallet().await.unwrap().relation_loaded("holder"));
        buyer_time.deposit(100).await.unwrap();
        expected.push(buyer_time.wallet().await.unwrap().uuid());
    }
    let ids: Vec<i64> = buyer_times.iter().map(|buyer| buyer.key()).collect();
    let buyers = crate::support::buyers::Buyer::with_wallet_transactions(&ids, 10)
        .await
        .unwrap();
    let mut uuids = Vec::new();
    let mut balances = Vec::new();
    for buyer in &buyers {
        assert!(buyer.relation_loaded("wallet").await.unwrap());
        assert!(buyer.wallet().await.unwrap().relation_loaded("holder"));
        assert!(
            buyer
                .wallet()
                .await
                .unwrap()
                .relation_loaded("walletTransactions")
        );
        uuids.push(buyer.wallet().await.unwrap().uuid());
        balances.push(buyer.wallet().await.unwrap().balance_int().await.unwrap());
    }
    assert_eq!(
        uuids.iter().collect::<std::collections::HashSet<_>>().len(),
        10
    );
    assert_eq!(
        balances
            .iter()
            .collect::<std::collections::HashSet<_>>()
            .len(),
        1
    );
    assert_eq!(uuids, expected);
    fixtures.finish().unwrap();
}

#[laravel::test(app=crate::support::create_app)]
async fn test_multi_wallets(_app: laravel::Application) {
    let fixtures = crate::support::fixture_inputs::begin_case(
        "Bavix\\Wallet\\Test\\Units\\Domain\\EagerLoadingTest::test_multi_wallets",
    )
    .await
    .unwrap();
    let multi = fixtures.user_multi().await.unwrap();
    multi
        .create_wallet(vec![(
            "name".into(),
            jwallet::records::AttributeValue::Text("Hello".into()),
        )])
        .await
        .unwrap();
    multi
        .create_wallet(vec![(
            "name".into(),
            jwallet::records::AttributeValue::Text("World".into()),
        )])
        .await
        .unwrap();
    let user = crate::support::user_multi::UserMulti::find_with_wallet_transactions(multi.key())
        .await
        .unwrap()
        .expect("source actual UserMulti query result");
    assert!(user.relation_loaded("wallets").await.unwrap());
    assert!(!user.loaded_wallets().await.unwrap().is_empty());
    for wallet in user.loaded_wallets().await.unwrap() {
        assert!(wallet.relation_loaded("walletTransactions"));
    }
    assert!(user.get_wallet("hello").await.unwrap().is_some());
    assert!(user.get_wallet("world").await.unwrap().is_some());
    assert!(
        user.get_wallet("hello")
            .await
            .unwrap()
            .expect("source wallet receiver")
            .relation_loaded("holder")
    );
    assert!(
        user.is_same_payable(
            user.get_wallet("hello")
                .await
                .unwrap()
                .expect("source wallet receiver")
                .holder()
                .await
                .unwrap()
                .as_deref()
        )
    );
    fixtures.finish().unwrap();
}

#[laravel::test(app=crate::support::create_app)]
async fn test_eager_loader_pay(_app: laravel::Application) {
    let fixtures = crate::support::fixture_inputs::begin_case(
        "Bavix\\Wallet\\Test\\Units\\Domain\\EagerLoadingTest::test_eager_loader_pay",
    )
    .await
    .unwrap();
    let buyer = fixtures.buyer().await.unwrap();
    let mut products = Vec::new();
    for _ in 0..50 {
        products.push(fixtures.item(Some(5), Some(1)).await.unwrap());
    }
    let mut product_ids = Vec::new();
    for product in &products {
        product_ids.push(
            i64::try_from(
                product
                    .record
                    .as_ref()
                    .expect("source persisted Item fixture")
                    .id,
            )
            .unwrap(),
        );
        assert_eq!(
            super::commerce_support::balance_int(product).await.unwrap(),
            0
        );
        assert!(
            !super::commerce_support::wallet(product)
                .await
                .unwrap()
                .exists()
        );
        assert!(
            super::commerce_support::wallet(product)
                .await
                .unwrap()
                .save_quietly()
                .await
                .unwrap()
        );
    }
    products = crate::support::items::Item::find_by_keys(&product_ids)
        .await
        .unwrap();
    let mut cart = (*laravel::resolve::<jwallet::cart::Cart<'static>>()
        .await
        .unwrap())
    .clone();
    for product in &products {
        cart = cart.with_item(product, 5, None, None).unwrap();
    }
    let transfers = super::commerce_support::force_pay_cart(&buyer, &cart)
        .await
        .unwrap();
    assert_eq!(
        -crate::support::php_int(&cart.get_total(&buyer).await.unwrap()),
        buyer.balance_int().await.unwrap()
    );
    assert_eq!(transfers.len(), 250);
    fixtures.finish().unwrap();
}
