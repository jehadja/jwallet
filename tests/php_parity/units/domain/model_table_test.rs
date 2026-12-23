// Ported from bavix/laravel-wallet (MIT), commit 8d1b74ba3d24e98821fe4391633b7d910a91159a.
// Source: tests/Units/Domain/ModelTableTest.php.

#[laravel::test(app=crate::support::create_app)]
async fn test_wallet_table_name(_app: laravel::Application) {
    let fixtures = crate::support::fixture_inputs::begin_case(
        "Bavix\\Wallet\\Test\\Units\\Domain\\ModelTableTest::test_wallet_table_name",
    )
    .await
    .unwrap();

    let user = fixtures.user().await.unwrap();
    assert_eq!(user.wallet().await.unwrap().get_table(), "wallet");
    fixtures.finish().unwrap();
}
#[laravel::test(app=crate::support::create_app)]
async fn test_transaction_table_name(_app: laravel::Application) {
    let fixtures = crate::support::fixture_inputs::begin_case(
        "Bavix\\Wallet\\Test\\Units\\Domain\\ModelTableTest::test_transaction_table_name",
    )
    .await
    .unwrap();

    let user = fixtures.user().await.unwrap();
    let transaction = user.deposit(100).await.unwrap();
    assert_eq!(transaction.get_table(), "transaction");
    fixtures.finish().unwrap();
}
#[laravel::test(app=crate::support::create_app)]
async fn test_transfer_table_name(_app: laravel::Application) {
    let fixtures = crate::support::fixture_inputs::begin_case(
        "Bavix\\Wallet\\Test\\Units\\Domain\\ModelTableTest::test_transfer_table_name",
    )
    .await
    .unwrap();

    let user1 = fixtures.user().await.unwrap();
    let user2 = fixtures.user().await.unwrap();
    user1.deposit(1000).await.unwrap();
    let transfer = user1.transfer(&user2, 1000).await.unwrap();
    assert_eq!(transfer.get_table(), "transfer");
    let manager = fixtures.manager().await.unwrap();
    user2.transfer(&manager, 1000).await.unwrap();
    assert_eq!(manager.balance_int().await.unwrap(), 1000);
    fixtures.finish().unwrap();
}
#[laravel::test(app=crate::support::create_app)]
async fn test_purchase_table_name(_app: laravel::Application) {
    let fixtures = crate::support::fixture_inputs::begin_case(
        "Bavix\\Wallet\\Test\\Units\\Domain\\ModelTableTest::test_purchase_table_name",
    )
    .await
    .unwrap();

    assert_eq!(
        laravel::resolve::<jwallet::models::Purchase>()
            .await
            .unwrap()
            .get_table(),
        "purchase"
    );
    fixtures.finish().unwrap();
}

#[laravel::test(app=crate::support::create_app)]
async fn test_regular_transfer_does_not_write_purchase_ledger(_app: laravel::Application) {
    let fixtures = crate::support::fixture_inputs::begin_case("Bavix\\Wallet\\Test\\Units\\Domain\\ModelTableTest::test_regular_transfer_does_not_write_purchase_ledger").await.unwrap();

    let from = fixtures.user().await.unwrap();
    let to = fixtures.user().await.unwrap();
    from.deposit(100).await.unwrap();
    let transfer = from.transfer(&to, 30).await.unwrap();
    let purchase_table = laravel::resolve::<jwallet::config::WalletConfigure>()
        .await
        .unwrap()
        .purchase_table()
        .unwrap();
    assert!(
        !crate::support::purchase_transfer_exists(&purchase_table, transfer.key().as_ref())
            .await
            .unwrap()
    );
    fixtures.finish().unwrap();
}
#[laravel::test(app=crate::support::create_app)]
async fn test_purchase_model_casts_and_relations(_app: laravel::Application) {
    let fixtures = crate::support::fixture_inputs::begin_case("Bavix\\Wallet\\Test\\Units\\Domain\\ModelTableTest::test_purchase_model_casts_and_relations").await.unwrap();

    let buyer = fixtures.user().await.unwrap();
    let seller = fixtures.user().await.unwrap();
    buyer.deposit(50).await.unwrap();
    let transfer = buyer.transfer(&seller, 10).await.unwrap();
    laravel::resolve::<jwallet::models::Purchase>()
        .await
        .unwrap()
        .new_query()
        .create(jwallet::models::PurchaseAttributes {
            transfer_id: transfer.key(),
            from_id: transfer.from_key(),
            to_id: transfer.to_key(),
            status: transfer.status(),
        })
        .await
        .unwrap();
    let purchase = laravel::resolve::<jwallet::models::Purchase>()
        .await
        .unwrap()
        .new_query()
        .first_or_fail()
        .await
        .unwrap();
    assert_eq!(
        purchase
            .transfer()
            .await
            .unwrap()
            .expect("source transfer relation")
            .key(),
        transfer.key()
    );
    assert_eq!(
        purchase
            .from_wallet()
            .await
            .unwrap()
            .expect("source from relation")
            .key(),
        transfer.from_key()
    );
    assert_eq!(
        purchase
            .to_wallet()
            .await
            .unwrap()
            .expect("source to relation")
            .key(),
        transfer.to_key()
    );
    assert_eq!(purchase.status(), transfer.status());
    fixtures.finish().unwrap();
}
