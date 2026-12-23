// Ported from bavix/laravel-wallet (MIT), commit 8d1b74ba3d24e98821fe4391633b7d910a91159a.
// Source: tests/Units/Domain/WalletTest.php.
use jwallet::models::TransactionType;
use jwallet::{Error, ErrorKind};
type ScenarioError = Box<dyn std::error::Error + Send + Sync>;

fn expect_domain(failure: ScenarioError, kind: ErrorKind, code: &str, message: &str) {
    let error = failure
        .downcast_ref::<Error>()
        .expect("source domain exception, not unrelated transport failure");
    assert_eq!(error.kind(), kind);
    assert_eq!(error.code(), code);
    assert!(crate::support::php_message_strict_pattern(
        message,
        error.message()
    ));
}

#[laravel::test(app = crate::support::create_app)]
async fn test_deposit(_app: laravel::Application) {
    let fixtures = crate::support::fixture_inputs::begin_case(
        "Bavix\\Wallet\\Test\\Units\\Domain\\WalletTest::test_deposit",
    )
    .await
    .unwrap();

    let user = fixtures.user().await.unwrap();
    assert_eq!(user.balance_int().await.unwrap(), 0);
    user.deposit(10).await.unwrap();
    assert_eq!(user.balance_int().await.unwrap(), 10);
    user.deposit(10).await.unwrap();
    assert_eq!(user.balance_int().await.unwrap(), 20);
    user.deposit(980).await.unwrap();
    assert_eq!(user.balance_int().await.unwrap(), 1000);
    assert_eq!(user.transactions().await.unwrap().count().await.unwrap(), 3);
    user.withdraw(user.balance_int().await.unwrap())
        .await
        .unwrap();
    assert_eq!(user.balance_int().await.unwrap(), 0);
    assert_eq!(
        user.transactions()
            .await
            .unwrap()
            .where_type(TransactionType::Deposit)
            .count()
            .await
            .unwrap(),
        3
    );
    assert_eq!(
        user.transactions()
            .await
            .unwrap()
            .where_type(TransactionType::Withdraw)
            .count()
            .await
            .unwrap(),
        1
    );
    assert_eq!(user.transactions().await.unwrap().count().await.unwrap(), 4);
    fixtures.finish().unwrap();
}

#[laravel::test(app = crate::support::create_app)]
async fn test_invalid_deposit(_app: laravel::Application) {
    let fixtures = crate::support::fixture_inputs::begin_case(
        "Bavix\\Wallet\\Test\\Units\\Domain\\WalletTest::test_invalid_deposit",
    )
    .await
    .unwrap();

    let scenario: Result<(), ScenarioError> = async {
        let user = fixtures.user().await?;
        user.deposit(-1).await?;
        Ok(())
    }
    .await;
    expect_domain(
        scenario.unwrap_err(),
        ErrorKind::AmountInvalid,
        "1",
        "The price should be positive",
    );
    fixtures.finish().unwrap();
}

#[laravel::test(app = crate::support::create_app)]
async fn test_invalid_withdraw(_app: laravel::Application) {
    let fixtures = crate::support::fixture_inputs::begin_case(
        "Bavix\\Wallet\\Test\\Units\\Domain\\WalletTest::test_invalid_withdraw",
    )
    .await
    .unwrap();

    let scenario: Result<(), ScenarioError> = async {
        let user = fixtures.user().await?;
        user.deposit(1).await?;
        user.withdraw(-1).await?;
        Ok(())
    }
    .await;
    expect_domain(
        scenario.unwrap_err(),
        ErrorKind::AmountInvalid,
        "1",
        "The price should be positive",
    );
    fixtures.finish().unwrap();
}

#[laravel::test(app = crate::support::create_app)]
async fn test_withdraw(_app: laravel::Application) {
    let fixtures = crate::support::fixture_inputs::begin_case(
        "Bavix\\Wallet\\Test\\Units\\Domain\\WalletTest::test_withdraw",
    )
    .await
    .unwrap();

    let scenario: Result<(), ScenarioError> = async {
        let user = fixtures.user().await?;
        assert_eq!(user.balance_int().await?, 0);
        user.deposit(100).await?;
        assert_eq!(user.balance_int().await?, 100);
        user.withdraw(10).await?;
        assert_eq!(user.balance_int().await?, 90);
        user.withdraw(81).await?;
        assert_eq!(user.balance_int().await?, 9);
        user.withdraw(9).await?;
        assert_eq!(user.balance_int().await?, 0);
        user.withdraw(1).await?;
        Ok(())
    }
    .await;
    expect_domain(
        scenario.unwrap_err(),
        ErrorKind::BalanceIsEmpty,
        "2",
        "Wallet is empty",
    );
    fixtures.finish().unwrap();
}

#[laravel::test(app = crate::support::create_app)]
async fn test_balance_is_empty_withdraw(_app: laravel::Application) {
    let fixtures = crate::support::fixture_inputs::begin_case(
        "Bavix\\Wallet\\Test\\Units\\Domain\\WalletTest::test_balance_is_empty_withdraw",
    )
    .await
    .unwrap();

    let scenario: Result<(), ScenarioError> = async {
        let user = fixtures.user().await?;
        user.withdraw(-1).await?;
        Ok(())
    }
    .await;
    expect_domain(
        scenario.unwrap_err(),
        ErrorKind::BalanceIsEmpty,
        "2",
        "Wallet is empty",
    );
    fixtures.finish().unwrap();
}

#[laravel::test(app = crate::support::create_app)]
async fn test_insufficient_funds_withdraw(_app: laravel::Application) {
    let fixtures = crate::support::fixture_inputs::begin_case(
        "Bavix\\Wallet\\Test\\Units\\Domain\\WalletTest::test_insufficient_funds_withdraw",
    )
    .await
    .unwrap();

    let scenario: Result<(), ScenarioError> = async {
        let user = fixtures.user().await?;
        user.deposit(1).await?;
        user.withdraw(2).await?;
        Ok(())
    }
    .await;
    expect_domain(
        scenario.unwrap_err(),
        ErrorKind::InsufficientFunds,
        "16",
        "Insufficient funds",
    );
    fixtures.finish().unwrap();
}

#[laravel::test(app = crate::support::create_app)]
async fn test_balance_is_empty(_app: laravel::Application) {
    let fixtures = crate::support::fixture_inputs::begin_case(
        "Bavix\\Wallet\\Test\\Units\\Domain\\WalletTest::test_balance_is_empty",
    )
    .await
    .unwrap();

    let scenario: Result<(), ScenarioError> = async {
        let user = fixtures.user().await?;
        assert_eq!(user.balance_int().await?, 0);
        user.withdraw(1).await?;
        Ok(())
    }
    .await;
    expect_domain(
        scenario.unwrap_err(),
        ErrorKind::BalanceIsEmpty,
        "2",
        "Wallet is empty",
    );
    fixtures.finish().unwrap();
}

#[laravel::test(app = crate::support::create_app)]
async fn test_confirmed(_app: laravel::Application) {
    let fixtures = crate::support::fixture_inputs::begin_case(
        "Bavix\\Wallet\\Test\\Units\\Domain\\WalletTest::test_confirmed",
    )
    .await
    .unwrap();

    let user = fixtures.user().await.unwrap();
    assert_eq!(user.balance_int().await.unwrap(), 0);
    user.deposit(1).await.unwrap();
    assert_eq!(user.balance_int().await.unwrap(), 1);
    user.withdraw_with_options(1, None, false).await.unwrap();
    assert_eq!(user.balance_int().await.unwrap(), 1);
    user.withdraw(1).await.unwrap();
    assert_eq!(user.balance_int().await.unwrap(), 0);
    fixtures.finish().unwrap();
}

#[laravel::test(app = crate::support::create_app)]
async fn test_recalculate(_app: laravel::Application) {
    let fixtures = crate::support::fixture_inputs::begin_case(
        "Bavix\\Wallet\\Test\\Units\\Domain\\WalletTest::test_recalculate",
    )
    .await
    .unwrap();

    let user = fixtures.user().await.unwrap();
    assert_eq!(user.balance_int().await.unwrap(), 0);
    user.deposit_with_options(100, None, false).await.unwrap();
    assert_eq!(user.balance_int().await.unwrap(), 0);
    user.transactions()
        .await
        .unwrap()
        .update_confirmed(true)
        .await
        .unwrap();
    assert_eq!(user.balance_int().await.unwrap(), 0);
    user.wallet()
        .await
        .unwrap()
        .refresh_balance()
        .await
        .unwrap();
    assert_eq!(user.balance_int().await.unwrap(), 100);
    user.withdraw(user.balance_int().await.unwrap())
        .await
        .unwrap();
    assert_eq!(user.balance_int().await.unwrap(), 0);
    fixtures.finish().unwrap();
}

#[laravel::test(app = crate::support::create_app)]
async fn test_crash(_app: laravel::Application) {
    let fixtures = crate::support::fixture_inputs::begin_case(
        "Bavix\\Wallet\\Test\\Units\\Domain\\WalletTest::test_crash",
    )
    .await
    .unwrap();

    let user = fixtures.user().await.unwrap();
    user.deposit(10000).await.unwrap();
    assert_eq!(user.balance_int().await.unwrap(), 10000);
    // The source catches conditionally: do not impose a new must-throw expectation.
    let attempted: Result<(), ScenarioError> = async {
        laravel::resolve::<jwallet::database::DatabaseService>()
            .await
            .map_err(Error::from_framework_transport)?
            .transaction(async || {
                assert_eq!(
                    crate::support::php_int(
                        &laravel::resolve::<jwallet::regulator::RegulatorService>()
                            .await
                            .map_err(Error::from_framework_transport)?
                            .diff(user.wallet().await?.as_ref())
                            .unwrap()
                    ),
                    0
                );
                user.withdraw(10000).await?;
                assert_eq!(
                    crate::support::php_int(
                        &laravel::resolve::<jwallet::regulator::RegulatorService>()
                            .await
                            .map_err(Error::from_framework_transport)?
                            .diff(user.wallet().await?.as_ref())
                            .unwrap()
                    ),
                    -10000
                );
                assert_eq!(
                    crate::support::php_int(
                        &laravel::resolve::<jwallet::regulator::RegulatorService>()
                            .await
                            .map_err(Error::from_framework_transport)?
                            .amount(user.wallet().await?.as_ref())
                            .await?
                    ),
                    0
                );
                Err::<(), Error>(Error::runtime("hello world"))
            })
            .await?;
        Ok(())
    }
    .await;
    if let Err(failure) = attempted {
        let error = failure
            .downcast_ref::<Error>()
            .expect("source TransactionFailed exception");
        assert_eq!(error.kind(), ErrorKind::TransactionFailed);
        let previous = error
            .previous()
            .expect("source previous exception is non-null");
        assert_eq!(previous.kind(), ErrorKind::Runtime);
        assert_eq!(previous.message(), "hello world");
    }
    assert_eq!(user.balance_int().await.unwrap(), 10000);
    assert_eq!(
        crate::support::php_int(
            &laravel::resolve::<jwallet::regulator::RegulatorService>()
                .await
                .unwrap()
                .diff(&user.wallet().await.unwrap())
                .unwrap()
        ),
        0
    );
    fixtures.finish().unwrap();
}

fn require_transfer(_: &std::sync::Arc<jwallet::models::Transfer>) {}
fn require_transaction(_: &std::sync::Arc<jwallet::models::Transaction>) {}

#[laravel::test(app = crate::support::create_app)]
async fn test_transfer(_app: laravel::Application) {
    let fixtures = crate::support::fixture_inputs::begin_case(
        "Bavix\\Wallet\\Test\\Units\\Domain\\WalletTest::test_transfer",
    )
    .await
    .unwrap();

    let first = fixtures.user().await.unwrap();
    let second = fixtures.user().await.unwrap();
    assert_ne!(first.key(), second.key());
    assert_eq!(first.balance_int().await.unwrap(), 0);
    assert_eq!(second.balance_int().await.unwrap(), 0);
    first.deposit(100).await.unwrap();
    assert_eq!(first.balance_int().await.unwrap(), 100);
    second.deposit(100).await.unwrap();
    assert_eq!(second.balance_int().await.unwrap(), 100);
    first.transfer(&second, 100).await.unwrap();
    assert_eq!(first.balance_int().await.unwrap(), 0);
    assert_eq!(second.balance_int().await.unwrap(), 200);
    second.transfer(&first, 100).await.unwrap();
    assert_eq!(second.balance_int().await.unwrap(), 100);
    assert_eq!(first.balance_int().await.unwrap(), 100);
    second.transfer(&first, 100).await.unwrap();
    assert_eq!(second.balance_int().await.unwrap(), 0);
    assert_eq!(first.balance_int().await.unwrap(), 200);
    first
        .withdraw(first.balance_int().await.unwrap())
        .await
        .unwrap();
    assert_eq!(first.balance_int().await.unwrap(), 0);
    assert!(first.safe_transfer(&second, 100).await.unwrap().is_none());
    assert_eq!(first.balance_int().await.unwrap(), 0);
    assert_eq!(second.balance_int().await.unwrap(), 0);
    require_transfer(&first.force_transfer(&second, 100).await.unwrap());
    assert_eq!(first.balance_int().await.unwrap(), -100);
    assert_eq!(second.balance_int().await.unwrap(), 100);
    require_transfer(&second.force_transfer(&first, 100).await.unwrap());
    assert_eq!(first.balance_int().await.unwrap(), 0);
    assert_eq!(second.balance_int().await.unwrap(), 0);
    fixtures.finish().unwrap();
}

#[laravel::test(app = crate::support::create_app)]
async fn test_transfer_wallet_not_exists(_app: laravel::Application) {
    let fixtures = crate::support::fixture_inputs::begin_case(
        "Bavix\\Wallet\\Test\\Units\\Domain\\WalletTest::test_transfer_wallet_not_exists",
    )
    .await
    .unwrap();

    let first = fixtures.user().await.unwrap();
    let second = fixtures.user().await.unwrap();
    assert_ne!(first.key(), second.key());
    require_transaction(&first.deposit(1000).await.unwrap());
    assert_eq!(first.balance_int().await.unwrap(), 1000);
    require_transfer(&first.transfer(&second, 500).await.unwrap());
    assert_eq!(first.balance_int().await.unwrap(), 500);
    assert_eq!(second.balance_int().await.unwrap(), 500);
    fixtures.finish().unwrap();
}

#[laravel::test(app = crate::support::create_app)]
async fn test_transfer_yourself(_app: laravel::Application) {
    let fixtures = crate::support::fixture_inputs::begin_case(
        "Bavix\\Wallet\\Test\\Units\\Domain\\WalletTest::test_transfer_yourself",
    )
    .await
    .unwrap();

    let user = fixtures.user().await.unwrap();
    assert_eq!(user.balance_int().await.unwrap(), 0);
    user.deposit(100).await.unwrap();
    user.transfer(&user, 100).await.unwrap();
    assert_eq!(user.balance_int().await.unwrap(), 100);
    user.withdraw(user.balance_int().await.unwrap())
        .await
        .unwrap();
    assert_eq!(user.balance_int().await.unwrap(), 0);
    fixtures.finish().unwrap();
}

#[laravel::test(app = crate::support::create_app)]
async fn test_default_wallet_customize(_app: laravel::Application) {
    let fixtures = crate::support::fixture_inputs::begin_case(
        "Bavix\\Wallet\\Test\\Units\\Domain\\WalletTest::test_default_wallet_customize",
    )
    .await
    .unwrap();

    let user = fixtures.user().await.unwrap();
    assert!(!user.wallet().await.unwrap().exists());
    user.wallet()
        .await
        .unwrap()
        .set_meta(Some(serde_json::json!({"internal": 1})))
        .unwrap();
    require_transaction(&user.deposit(100).await.unwrap());
    assert_eq!(user.balance_int().await.unwrap(), 100);
    let wallet = laravel::resolve::<jwallet::wallet::WalletService>()
        .await
        .unwrap()
        .find_wallet(user.wallet().await.unwrap().key())
        .await
        .unwrap();
    assert!(wallet.is_some());
    let internal = wallet
        .unwrap()
        .meta()
        .and_then(|meta| meta.get("internal").cloned())
        .unwrap_or(serde_json::json!(0));
    assert!(crate::support::php_array_same(
        &serde_json::json!(1),
        &internal
    ));
    fixtures.finish().unwrap();
}

#[laravel::test(app = crate::support::create_app)]
async fn test_get_dynamic_default_slug(_app: laravel::Application) {
    let fixtures = crate::support::fixture_inputs::begin_case(
        "Bavix\\Wallet\\Test\\Units\\Domain\\WalletTest::test_get_dynamic_default_slug",
    )
    .await
    .unwrap();

    use crate::support::user_dynamic::UserDynamic;
    let user = fixtures.user_dynamic().await.unwrap();
    assert!(!user.relation_loaded("wallet").await.unwrap());
    require_transaction(&user.deposit(100).await.unwrap());
    assert_eq!(user.balance_int().await.unwrap(), 100);
    assert!(user.relation_loaded("wallet").await.unwrap());
    assert_eq!(
        user.wallet().await.unwrap().slug(),
        format!("default-{}", user.email())
    );
    let user_found = UserDynamic::find(user.key())
        .await
        .unwrap()
        .expect("source native query finds persisted holder");
    assert!(!user_found.relation_loaded("wallet").await.unwrap());
    assert_eq!(
        user_found.wallet().await.unwrap().slug(),
        format!("default-{}", user.email())
    );
    fixtures.finish().unwrap();
}

#[laravel::test(app = crate::support::create_app)]
async fn test_stored_balance_after_the_same_steps(_app: laravel::Application) {
    let fixtures = crate::support::fixture_inputs::begin_case(
        "Bavix\\Wallet\\Test\\Units\\Domain\\WalletTest::test_stored_balance_after_the_same_steps",
    )
    .await
    .unwrap();

    let user = fixtures.user().await.unwrap();
    let wallet = user.wallet().await.unwrap();
    wallet.deposit(1000, None, true).await.unwrap();
    laravel::db::transaction(async |_tx| Ok(wallet.deposit(100, None, false).await?))
        .await
        .unwrap();
    wallet.withdraw(300, None, true).await.unwrap();
    let refreshed = wallet.refresh().await.unwrap();
    assert_eq!(
        crate::support::php_number_int(refreshed.raw_original_balance()),
        700
    );
    fixtures.finish().unwrap();
}

#[laravel::test(app = crate::support::create_app)]
async fn test_balance_int_once_the_pending_state_is_cleared(_app: laravel::Application) {
    let fixtures = crate::support::fixture_inputs::begin_case("Bavix\\Wallet\\Test\\Units\\Domain\\WalletTest::test_balance_int_once_the_pending_state_is_cleared").await.unwrap();

    let user = fixtures.user().await.unwrap();
    let wallet = user.wallet().await.unwrap();
    wallet.deposit(1000, None, true).await.unwrap();
    laravel::db::transaction(async |_tx| Ok(wallet.deposit(100, None, false).await?))
        .await
        .unwrap();
    wallet.withdraw(300, None, true).await.unwrap();
    laravel::db::transaction(async |_tx| Ok(())).await.unwrap();
    assert_eq!(wallet.balance_int().await.unwrap(), 700);
    fixtures.finish().unwrap();
}

#[laravel::test(app = crate::support::create_app)]
async fn test_find_user_by_exists_wallet(_app: laravel::Application) {
    let fixtures = crate::support::fixture_inputs::begin_case(
        "Bavix\\Wallet\\Test\\Units\\Domain\\WalletTest::test_find_user_by_exists_wallet",
    )
    .await
    .unwrap();

    use crate::support::users::User;
    let mut users = Vec::new();
    for _ in 0..10 {
        users.push(fixtures.user().await.unwrap());
    }
    assert_eq!(users.len(), 10);
    let user = users.first().unwrap();
    assert_eq!(user.balance_int().await.unwrap(), 0);
    assert!(!user.wallet().await.unwrap().exists());
    let mut ids = Vec::new();
    for other in &users {
        ids.push(other.key());
        if !std::ptr::eq(user, other) {
            assert!(!other.wallet().await.unwrap().exists());
        }
    }
    assert_eq!(User::with_wallets(&ids, true).await.unwrap().len(), 0);
    assert_eq!(User::with_wallets(&ids, false).await.unwrap().len(), 10);
    fixtures.finish().unwrap();
}

#[laravel::test(app = crate::support::create_app)]
async fn test_balance_change_not_persisted(_app: laravel::Application) {
    let fixtures = crate::support::fixture_inputs::begin_case(
        "Bavix\\Wallet\\Test\\Units\\Domain\\WalletTest::test_balance_change_not_persisted",
    )
    .await
    .unwrap();

    let user = fixtures.user().await.unwrap();
    let wallet = user.wallet().await.unwrap();
    // QueryInfo.joined_transaction observes the native zero-depth predicate.
    assert!(
        !crate::support::native_transaction_is_active()
            .await
            .unwrap()
    );
    wallet.deposit(1000, None, true).await.unwrap();
    assert_eq!(wallet.balance_int().await.unwrap(), 1000);
    laravel::db::transaction(async |_tx| Ok(wallet.deposit(100, None, false).await?))
        .await
        .unwrap();
    assert_eq!(wallet.balance_int().await.unwrap(), 1000);
    assert!(
        !crate::support::native_transaction_is_active()
            .await
            .unwrap()
    );
    wallet.withdraw(300, None, true).await.unwrap();
    assert_eq!(wallet.balance_int().await.unwrap(), 700);
    assert!(
        !crate::support::native_transaction_is_active()
            .await
            .unwrap()
    );
    let _raw_original = wallet.refresh().await.unwrap().raw_original_balance();
    assert_eq!(wallet.balance_int().await.unwrap(), 700);
    let balance = jwallet::models::Transaction::query()
        .where_wallet_id(wallet.key())
        .where_confirmed(true)
        .sum_amount()
        .await
        .unwrap();
    assert_eq!(crate::support::php_number_int(balance), 700);
    fixtures.finish().unwrap();
}
