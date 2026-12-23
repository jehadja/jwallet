// Ported from bavix/laravel-wallet (MIT), commit 8d1b74ba3d24e98821fe4391633b7d910a91159a.
// Source: tests/Units/Domain/BalanceTest.php; remaining source cases are not hidden/skipped.

use crate::support::{php_float, php_int};
use jwallet::bookkeeper::BookkeeperService;
use jwallet::config::WalletConfigure;

// These compile-time checks preserve source type predicates independently of value checks.
fn require_string(_: String) {}
fn require_integer(_: i64) {}
fn require_transaction(_: &std::sync::Arc<jwallet::models::Transaction>) {}

#[laravel::test(app = crate::support::create_app)]
async fn test_balance_wallet_not_exists(_app: laravel::Application) {
    let fixtures = crate::support::fixture_inputs::begin_case(
        "Bavix\\Wallet\\Test\\Units\\Domain\\BalanceTest::test_balance_wallet_not_exists",
    )
    .await
    .unwrap();
    let buyer = fixtures.buyer().await.unwrap();
    assert!(!buyer.relation_loaded("wallet").await.unwrap());
    assert_eq!(
        php_int(&buyer.wallet().await.unwrap().balance().await.unwrap()),
        0
    );
    assert!(!buyer.wallet().await.unwrap().exists());
    assert_eq!(
        buyer.wallet().await.unwrap().balance_int().await.unwrap(),
        0
    );
    assert!(!buyer.wallet().await.unwrap().exists());
    assert_eq!(
        php_float(&buyer.wallet().await.unwrap().balance_float().await.unwrap()),
        0.0
    );
    assert!(!buyer.wallet().await.unwrap().exists());
    assert_eq!(
        buyer
            .wallet()
            .await
            .unwrap()
            .balance_float_num()
            .await
            .unwrap(),
        0.0
    );
    assert!(!buyer.wallet().await.unwrap().exists());
    fixtures.finish().unwrap();
}

#[laravel::test(app = crate::support::create_app)]
async fn test_deposit_wallet_exists(_app: laravel::Application) {
    let fixtures = crate::support::fixture_inputs::begin_case(
        "Bavix\\Wallet\\Test\\Units\\Domain\\BalanceTest::test_deposit_wallet_exists",
    )
    .await
    .unwrap();
    let buyer = fixtures.buyer().await.unwrap();
    assert!(!buyer.relation_loaded("wallet").await.unwrap());
    buyer.deposit(1).await.unwrap();
    assert!(buyer.relation_loaded("wallet").await.unwrap());
    assert!(buyer.wallet().await.unwrap().exists());
    fixtures.finish().unwrap();
}

#[laravel::test(app = crate::support::create_app)]
async fn test_set_name_attribute(_app: laravel::Application) {
    let fixtures = crate::support::fixture_inputs::begin_case(
        "Bavix\\Wallet\\Test\\Units\\Domain\\BalanceTest::test_set_name_attribute",
    )
    .await
    .unwrap();
    let buyer = fixtures.buyer().await.unwrap();
    assert!(!buyer.relation_loaded("wallet").await.unwrap());
    buyer
        .wallet()
        .await
        .unwrap()
        .unset_attribute("slug")
        .unwrap();
    buyer
        .wallet()
        .await
        .unwrap()
        .unset_attribute("name")
        .unwrap();
    buyer.wallet().await.unwrap().set_name("test").unwrap();
    buyer.wallet().await.unwrap().save().await.unwrap();
    buyer.deposit(1).await.unwrap();
    assert!(buyer.relation_loaded("wallet").await.unwrap());
    assert!(buyer.wallet().await.unwrap().exists());
    assert_eq!(buyer.wallet().await.unwrap().name(), "test");
    assert_eq!(buyer.wallet().await.unwrap().slug(), "test");
    assert!(buyer.wallet().await.unwrap().force_delete().await.unwrap());
    assert!(!buyer.wallet().await.unwrap().exists());

    buyer.wallet().await.unwrap().set_name("test2").unwrap();
    buyer.wallet().await.unwrap().save().await.unwrap();
    assert_eq!(buyer.wallet().await.unwrap().name(), "test2");
    assert_eq!(buyer.wallet().await.unwrap().slug(), "test");

    buyer.wallet().await.unwrap().set_name("test3").unwrap();
    buyer.wallet().await.unwrap().save().await.unwrap();
    assert_eq!(buyer.wallet().await.unwrap().name(), "test3");
    assert_eq!(buyer.wallet().await.unwrap().slug(), "test");
    fixtures.finish().unwrap();
}

#[laravel::test(app = crate::support::create_app)]
async fn test_decimal_places(_app: laravel::Application) {
    let fixtures = crate::support::fixture_inputs::begin_case(
        "Bavix\\Wallet\\Test\\Units\\Domain\\BalanceTest::test_decimal_places",
    )
    .await
    .unwrap();
    let configuration = laravel::resolve::<WalletConfigure>().await.unwrap();
    configuration.set_creating_decimal_places(3).unwrap();
    let buyer = fixtures.buyer().await.unwrap();
    assert!(!buyer.relation_loaded("wallet").await.unwrap());
    buyer.deposit(1).await.unwrap();
    assert_eq!(buyer.wallet().await.unwrap().decimal_places(), 3);
    fixtures.finish().unwrap();
}

#[laravel::test(app = crate::support::create_app)]
async fn test_check_type(_app: laravel::Application) {
    let fixtures = crate::support::fixture_inputs::begin_case(
        "Bavix\\Wallet\\Test\\Units\\Domain\\BalanceTest::test_check_type",
    )
    .await
    .unwrap();
    let buyer = fixtures.buyer().await.unwrap();
    buyer.deposit(1000).await.unwrap();
    require_string(buyer.balance().await.unwrap());
    require_string(buyer.wallet().await.unwrap().balance_float().await.unwrap());
    require_integer(buyer.balance_int().await.unwrap());
    assert_eq!(buyer.balance().await.unwrap(), "1000");
    assert_eq!(
        buyer.wallet().await.unwrap().balance_float().await.unwrap(),
        "10.00"
    );
    assert_eq!(buyer.balance_int().await.unwrap(), 1000);
    fixtures.finish().unwrap();
}

#[laravel::test(app = crate::support::create_app)]
async fn test_can_withdraw(_app: laravel::Application) {
    let fixtures = crate::support::fixture_inputs::begin_case(
        "Bavix\\Wallet\\Test\\Units\\Domain\\BalanceTest::test_can_withdraw",
    )
    .await
    .unwrap();
    let buyer = fixtures.buyer().await.unwrap();
    assert!(buyer.can_withdraw(0, false).await.unwrap());
    buyer.force_withdraw(1).await.unwrap();
    assert!(!buyer.can_withdraw(0, false).await.unwrap());
    assert!(buyer.can_withdraw(0, true).await.unwrap());
    fixtures.finish().unwrap();
}

#[laravel::test(app = crate::support::create_app)]
async fn test_withdraw_wallet_exists(_app: laravel::Application) {
    let fixtures = crate::support::fixture_inputs::begin_case(
        "Bavix\\Wallet\\Test\\Units\\Domain\\BalanceTest::test_withdraw_wallet_exists",
    )
    .await
    .unwrap();
    let buyer = fixtures.buyer().await.unwrap();
    assert!(!buyer.relation_loaded("wallet").await.unwrap());
    assert_eq!(buyer.balance_int().await.unwrap(), 0);
    buyer.force_withdraw(1).await.unwrap();
    assert_eq!(buyer.balance_int().await.unwrap(), -1);
    assert!(buyer.relation_loaded("wallet").await.unwrap());
    assert!(buyer.wallet().await.unwrap().exists());
    assert!(buyer.balance_int().await.unwrap() < 0);
    fixtures.finish().unwrap();
}

#[laravel::test(app = crate::support::create_app)]
async fn test_get_balance(_app: laravel::Application) {
    let fixtures = crate::support::fixture_inputs::begin_case(
        "Bavix\\Wallet\\Test\\Units\\Domain\\BalanceTest::test_get_balance",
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
    assert_eq!(bookkeeper.amount(&wallet).await.unwrap(), "0");
    fixtures.finish().unwrap();
}

#[laravel::test(app = crate::support::create_app)]
async fn test_meta_modify(_app: laravel::Application) {
    let fixtures = crate::support::fixture_inputs::begin_case(
        "Bavix\\Wallet\\Test\\Units\\Domain\\BalanceTest::test_meta_modify",
    )
    .await
    .unwrap();
    let buyer = fixtures.buyer().await.unwrap();
    let transaction = buyer.deposit(1000).await.unwrap();
    require_transaction(&transaction);
    let merged = crate::support::php_array_merge(
        transaction.meta(),
        serde_json::json!({
            "description": "Your transaction has been approved"
        }),
    );
    transaction.set_meta(Some(merged)).unwrap();
    assert!(transaction.save().await.unwrap());
    fixtures.finish().unwrap();
}

#[laravel::test(app = crate::support::create_app)]
async fn test_simple(_app: laravel::Application) {
    let fixtures = crate::support::fixture_inputs::begin_case(
        "Bavix\\Wallet\\Test\\Units\\Domain\\BalanceTest::test_simple",
    )
    .await
    .unwrap();
    let buyer = fixtures.buyer().await.unwrap();
    assert!(!buyer.relation_loaded("wallet").await.unwrap());
    let wallet = buyer.wallet().await.unwrap();
    assert!(!wallet.exists());
    assert_eq!(wallet.balance_int().await.unwrap(), 0);
    wallet.deposit(1000, None, true).await.unwrap();
    assert_eq!(wallet.balance_int().await.unwrap(), 1000);
    let regulator = laravel::resolve::<jwallet::regulator::RegulatorService>()
        .await
        .unwrap();
    let result = regulator.increase(&wallet, 100).await.unwrap();
    assert_eq!(php_int(&regulator.diff(&wallet).unwrap()), 100);
    assert_eq!(php_int(&regulator.amount(&wallet).await.unwrap()), 1100);
    assert_eq!(php_int(&result), 1100);
    assert_eq!(wallet.balance_int().await.unwrap(), 1100);
    assert!(wallet.refresh_balance().await.unwrap());
    assert_eq!(php_int(&regulator.diff(&wallet).unwrap()), 0);
    assert_eq!(php_int(&regulator.amount(&wallet).await.unwrap()), 1000);
    assert_eq!(wallet.balance_int().await.unwrap(), 1000);
    let key = wallet.key();
    assert!(wallet.force_delete().await.unwrap());
    assert!(!wallet.exists());
    assert_eq!(wallet.key(), key);
    let result = laravel::resolve::<jwallet::regulator::RegulatorService>()
        .await
        .unwrap()
        .increase(&wallet, 100)
        .await
        .unwrap();
    wallet
        .transactions()
        .await
        .unwrap()
        .where_wallet_id(key)
        .delete()
        .await
        .unwrap();
    assert!(!wallet.exists());
    assert_eq!(php_int(&result), 1100);
    wallet.refresh_balance().await.unwrap();
    assert!(wallet.exists());
    assert_eq!(wallet.balance_int().await.unwrap(), 0);
    wallet.deposit(1, None, true).await.unwrap();
    assert_eq!(wallet.balance_int().await.unwrap(), 1);
    fixtures.finish().unwrap();
}

#[laravel::test(app = crate::support::create_app)]
async fn test_equal_wallet(_app: laravel::Application) {
    let fixtures = crate::support::fixture_inputs::begin_case(
        "Bavix\\Wallet\\Test\\Units\\Domain\\BalanceTest::test_equal_wallet",
    )
    .await
    .unwrap();
    let buyer = fixtures.buyer().await.unwrap();
    let wallet = buyer.wallet().await.unwrap();
    assert_eq!(wallet.balance_int().await.unwrap(), 0);
    wallet.deposit(1000, None, true).await.unwrap();
    assert_eq!(wallet.balance_int().await.unwrap(), 1000);
    assert_eq!(
        wallet.wallet().await.unwrap().balance_int().await.unwrap(),
        1000
    );
    assert_eq!(wallet.key(), wallet.wallet().await.unwrap().key());
    assert_eq!(
        wallet.key(),
        wallet.wallet().await.unwrap().wallet().await.unwrap().key()
    );
    assert_eq!(
        wallet.key(),
        wallet
            .wallet()
            .await
            .unwrap()
            .wallet()
            .await
            .unwrap()
            .wallet()
            .await
            .unwrap()
            .key()
    );
    fixtures.finish().unwrap();
}

#[laravel::test(app = crate::support::create_app)]
async fn test_throw_update(_app: laravel::Application) {
    let fixtures = crate::support::fixture_inputs::begin_case(
        "Bavix\\Wallet\\Test\\Units\\Domain\\BalanceTest::test_throw_update",
    )
    .await
    .unwrap();
    use jwallet::models::WalletQueryProvider;
    type ScenarioError = Box<dyn std::error::Error + Send + Sync>;
    // PDO expectation starts before all real fixture/lazy-wallet actions.
    let scenario: Result<(), ScenarioError> = async {
        let buyer = fixtures.buyer().await?;
        assert!(!buyer.relation_loaded("wallet").await?);
        let wallet = buyer.wallet().await?;
        assert!(!wallet.exists());
        assert_eq!(wallet.balance_int().await?, 0);
        assert!(!wallet.exists());
        // Obtain the real model query ABI before building the source explicit double.
        let _query_prototype = wallet.new_query();
        // The source itself uses an explicit query/model double here.
        let mock_wallet = crate::support::models::UpdateFailingWallet::new();
        mock_wallet
            .new_query()
            .where_key(Some(jwallet::state::WalletKey::Integer(1)))
            .update(serde_json::json!({"balance":100}))
            .await?;
        Ok(())
    }
    .await;
    fixtures.finish().unwrap();
    let failure = scenario.unwrap_err();
    let error = failure
        .downcast_ref::<jwallet::Error>()
        .expect("source PDO exception, not unrelated transport failure");
    assert_eq!(error.kind(), jwallet::ErrorKind::Pdo);
}
