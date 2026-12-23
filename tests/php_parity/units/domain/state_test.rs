// Ported from bavix/laravel-wallet (MIT), commit 8d1b74ba3d24e98821fe4391633b7d910a91159a.
// Source: tests/Units/Domain/StateTest.php.

use crate::support::{php_int, php_number_int};
use jwallet::models::Wallet;
use jwallet::{
    bookkeeper::BookkeeperService, database::DatabaseService, regulator::RegulatorService,
};

#[laravel::test(app=crate::support::create_app)]
async fn test_force_update(_app: laravel::Application) {
    let fixtures = crate::support::fixture_inputs::begin_case(
        "Bavix\\Wallet\\Test\\Units\\Domain\\StateTest::test_force_update",
    )
    .await
    .unwrap();
    let buyer = fixtures.buyer().await.unwrap();
    let wallet = buyer.wallet().await.unwrap();
    assert_eq!(wallet.balance_int().await.unwrap(), 0);
    wallet.deposit(1000, None, true).await.unwrap();
    assert_eq!(wallet.balance_int().await.unwrap(), 1000);
    assert_eq!(
        php_int(
            &laravel::resolve::<RegulatorService>()
                .await
                .unwrap()
                .diff(&wallet)
                .unwrap()
        ),
        0
    );
    Wallet::query()
        .where_key(buyer.wallet().await.unwrap().key())
        .update(serde_json::json!({"balance":10}))
        .await
        .unwrap();
    laravel::resolve::<BookkeeperService>()
        .await
        .unwrap()
        .forget(buyer.wallet().await.unwrap().as_ref())
        .await
        .unwrap();
    let raw_original = wallet.raw_original_balance();
    assert_eq!(php_number_int(raw_original), 1000);
    wallet.refresh().await.unwrap();
    assert_eq!(wallet.balance_int().await.unwrap(), 10);
    let raw_original = wallet.raw_original_balance();
    assert_eq!(php_number_int(raw_original), 10);
    wallet.refresh_balance().await.unwrap();
    assert_eq!(wallet.balance_int().await.unwrap(), 1000);
    let raw_original = wallet.raw_original_balance();
    assert_eq!(php_number_int(raw_original), 1000);
    fixtures.finish().unwrap();
}

#[laravel::test(app=crate::support::create_app)]
async fn test_transaction_rollback(_app: laravel::Application) {
    let fixtures = crate::support::fixture_inputs::begin_case(
        "Bavix\\Wallet\\Test\\Units\\Domain\\StateTest::test_transaction_rollback",
    )
    .await
    .unwrap();
    let buyer = fixtures.buyer().await.unwrap();
    assert!(!buyer.relation_loaded("wallet").await.unwrap());
    let wallet = buyer.wallet().await.unwrap();
    assert!(!wallet.exists());
    assert_eq!(wallet.balance_int().await.unwrap(), 0);
    assert!(!wallet.exists());
    let bookkeeper = laravel::resolve::<BookkeeperService>().await.unwrap();
    let regulator = laravel::resolve::<RegulatorService>().await.unwrap();
    wallet.deposit(1000, None, true).await.unwrap();
    assert_eq!(php_int(&regulator.diff(&wallet).unwrap()), 0);
    assert_eq!(php_int(&regulator.amount(&wallet).await.unwrap()), 1000);
    assert_eq!(php_int(&bookkeeper.amount(&wallet).await.unwrap()), 1000);
    assert_eq!(wallet.balance_int().await.unwrap(), 1000);
    laravel::resolve::<DatabaseService>()
        .await
        .unwrap()
        .transaction(async || {
            wallet.deposit(10000, None, true).await?;
            assert_eq!(php_int(&regulator.diff(&wallet).unwrap()), 10000);
            assert_eq!(php_int(&regulator.amount(&wallet).await?), 11000);
            assert_eq!(php_int(&bookkeeper.amount(&wallet).await?), 1000);
            Ok(false) // Literal source false requests rollback.
        })
        .await
        .unwrap();
    assert_eq!(php_int(&regulator.diff(&wallet).unwrap()), 0);
    assert_eq!(php_int(&regulator.amount(&wallet).await.unwrap()), 1000);
    assert_eq!(php_int(&bookkeeper.amount(&wallet).await.unwrap()), 1000);
    assert_eq!(wallet.balance_int().await.unwrap(), 1000);
    fixtures.finish().unwrap();
}

#[laravel::test(app=crate::support::create_app)]
async fn test_refresh_in_transaction(_app: laravel::Application) {
    let fixtures = crate::support::fixture_inputs::begin_case(
        "Bavix\\Wallet\\Test\\Units\\Domain\\StateTest::test_refresh_in_transaction",
    )
    .await
    .unwrap();
    let buyer = fixtures.buyer().await.unwrap();
    buyer.deposit(10000).await.unwrap();
    let bookkeeper = laravel::resolve::<BookkeeperService>().await.unwrap();
    let regulator = laravel::resolve::<RegulatorService>().await.unwrap();
    bookkeeper
        .increase(buyer.wallet().await.unwrap().as_ref(), 100)
        .await
        .unwrap();
    assert_eq!(buyer.balance_int().await.unwrap(), 10100);
    laravel::resolve::<DatabaseService>()
        .await
        .unwrap()
        .transaction(async || {
            assert!(buyer.wallet().await?.refresh_balance().await?);
            assert_eq!(
                php_int(&regulator.diff(buyer.wallet().await?.as_ref()).unwrap()),
                -100
            );
            assert_eq!(
                php_int(&bookkeeper.amount(buyer.wallet().await?.as_ref()).await?),
                10100
            );
            assert_eq!(buyer.balance_int().await?, 10000);
            Ok(false)
        })
        .await
        .unwrap();
    assert_eq!(
        php_int(
            &regulator
                .diff(buyer.wallet().await.unwrap().as_ref())
                .unwrap()
        ),
        0
    );
    assert_eq!(
        php_int(
            &bookkeeper
                .amount(buyer.wallet().await.unwrap().as_ref())
                .await
                .unwrap()
        ),
        10100
    );
    assert_eq!(buyer.balance_int().await.unwrap(), 10100);
    laravel::resolve::<DatabaseService>()
        .await
        .unwrap()
        .transaction(async || {
            assert!(buyer.wallet().await?.refresh_balance().await?);
            assert_eq!(
                php_int(&regulator.diff(buyer.wallet().await?.as_ref()).unwrap()),
                -100
            );
            assert_eq!(
                php_int(&bookkeeper.amount(buyer.wallet().await?.as_ref()).await?),
                10100
            );
            assert_eq!(buyer.balance_int().await?, 10000);
            Ok(Vec::<serde_json::Value>::new()) // Literal source [] requests countable-empty rollback.
        })
        .await
        .unwrap();
    assert_eq!(
        php_int(
            &regulator
                .diff(buyer.wallet().await.unwrap().as_ref())
                .unwrap()
        ),
        0
    );
    assert_eq!(
        php_int(
            &bookkeeper
                .amount(buyer.wallet().await.unwrap().as_ref())
                .await
                .unwrap()
        ),
        10100
    );
    assert_eq!(buyer.balance_int().await.unwrap(), 10100);
    assert!(
        buyer
            .wallet()
            .await
            .unwrap()
            .refresh_balance()
            .await
            .unwrap()
    );
    assert_eq!(
        php_int(
            &regulator
                .diff(buyer.wallet().await.unwrap().as_ref())
                .unwrap()
        ),
        0
    );
    assert_eq!(
        php_int(
            &bookkeeper
                .amount(buyer.wallet().await.unwrap().as_ref())
                .await
                .unwrap()
        ),
        10000
    );
    assert_eq!(buyer.balance_int().await.unwrap(), 10000);
    fixtures.finish().unwrap();
}
