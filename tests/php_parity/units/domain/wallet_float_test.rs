// Ported from bavix/laravel-wallet (MIT), commit 8d1b74ba3d24e98821fe4391633b7d910a91159a.
// Source: tests/Units/Domain/WalletFloatTest.php.
use crate::support::php_float;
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
fn require_transfer(_: &std::sync::Arc<jwallet::models::Transfer>) {}

#[laravel::test(app = crate::support::create_app)]
async fn test_deposit(_app: laravel::Application) {
    let fixtures = crate::support::fixture_inputs::begin_case(
        "Bavix\\Wallet\\Test\\Units\\Domain\\WalletFloatTest::test_deposit",
    )
    .await
    .unwrap();

    let user = fixtures.user_float().await.unwrap();
    assert_eq!(user.balance_int().await.unwrap(), 0);
    assert_eq!(php_float(&user.balance_float().await.unwrap()), 0.0);
    assert_eq!(user.balance_float_num().await.unwrap(), 0.0);
    user.deposit_float(0.1).await.unwrap();
    assert_eq!(user.balance_int().await.unwrap(), 10);
    assert_eq!(php_float(&user.balance_float().await.unwrap()), 0.1);
    assert_eq!(user.balance_float_num().await.unwrap(), 0.1);
    user.deposit_float(1.25).await.unwrap();
    assert_eq!(user.balance_int().await.unwrap(), 135);
    assert_eq!(php_float(&user.balance_float().await.unwrap()), 1.35);
    assert_eq!(user.balance_float_num().await.unwrap(), 1.35);
    user.deposit(865).await.unwrap();
    assert_eq!(user.balance_int().await.unwrap(), 1000);
    assert_eq!(php_float(&user.balance_float().await.unwrap()), 10.0);
    assert_eq!(user.balance_float_num().await.unwrap(), 10.0);
    assert_eq!(user.transactions().await.unwrap().count().await.unwrap(), 3);
    user.withdraw(user.balance().await.unwrap()).await.unwrap();
    assert_eq!(user.balance_int().await.unwrap(), 0);
    assert_eq!(php_float(&user.balance_float().await.unwrap()), 0.0);
    assert_eq!(user.balance_float_num().await.unwrap(), 0.0);
    fixtures.finish().unwrap();
}

#[laravel::test(app = crate::support::create_app)]
async fn test_invalid_deposit(_app: laravel::Application) {
    let fixtures = crate::support::fixture_inputs::begin_case(
        "Bavix\\Wallet\\Test\\Units\\Domain\\WalletFloatTest::test_invalid_deposit",
    )
    .await
    .unwrap();

    let scenario: Result<(), ScenarioError> = async {
        let user = fixtures.user_float().await?;
        user.deposit_float(-1).await?;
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
        "Bavix\\Wallet\\Test\\Units\\Domain\\WalletFloatTest::test_withdraw",
    )
    .await
    .unwrap();

    let scenario: Result<(), ScenarioError> = async {
        let user = fixtures.user_float().await?;
        assert_eq!(user.balance_int().await?, 0);
        user.deposit_float(1).await?;
        assert_eq!(php_float(&user.balance_float().await?), 1.0);
        user.withdraw_float(0.1).await?;
        assert_eq!(php_float(&user.balance_float().await?), 0.9);
        user.withdraw_float(0.81).await?;
        assert_eq!(php_float(&user.balance_float().await?), 0.09);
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
async fn test_invalid_withdraw(_app: laravel::Application) {
    let fixtures = crate::support::fixture_inputs::begin_case(
        "Bavix\\Wallet\\Test\\Units\\Domain\\WalletFloatTest::test_invalid_withdraw",
    )
    .await
    .unwrap();

    let scenario: Result<(), ScenarioError> = async {
        let user = fixtures.user_float().await?;
        user.withdraw_float(-1).await?;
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
async fn test_transfer(_app: laravel::Application) {
    let fixtures = crate::support::fixture_inputs::begin_case(
        "Bavix\\Wallet\\Test\\Units\\Domain\\WalletFloatTest::test_transfer",
    )
    .await
    .unwrap();

    let first = fixtures.user_float().await.unwrap();
    let second = fixtures.user_float().await.unwrap();
    assert_ne!(first.key(), second.key());
    assert_eq!(php_float(&first.balance_float().await.unwrap()), 0.0);
    assert_eq!(php_float(&second.balance_float().await.unwrap()), 0.0);
    first.deposit_float(1).await.unwrap();
    assert_eq!(php_float(&first.balance_float().await.unwrap()), 1.0);
    second.deposit_float(1).await.unwrap();
    assert_eq!(php_float(&second.balance_float().await.unwrap()), 1.0);
    first.transfer_float(&second, 1).await.unwrap();
    assert_eq!(php_float(&first.balance_float().await.unwrap()), 0.0);
    assert_eq!(php_float(&second.balance_float().await.unwrap()), 2.0);
    second.transfer_float(&first, 1).await.unwrap();
    assert_eq!(php_float(&second.balance_float().await.unwrap()), 1.0);
    assert_eq!(php_float(&first.balance_float().await.unwrap()), 1.0);
    second.transfer_float(&first, 1).await.unwrap();
    assert_eq!(php_float(&second.balance_float().await.unwrap()), 0.0);
    assert_eq!(php_float(&first.balance_float().await.unwrap()), 2.0);
    first
        .withdraw_float(first.balance_float().await.unwrap())
        .await
        .unwrap();
    assert_eq!(php_float(&first.balance_float().await.unwrap()), 0.0);
    assert!(
        first
            .safe_transfer_float(&second, 1)
            .await
            .unwrap()
            .is_none()
    );
    assert_eq!(php_float(&first.balance_float().await.unwrap()), 0.0);
    assert_eq!(php_float(&second.balance_float().await.unwrap()), 0.0);
    require_transfer(&first.force_transfer_float(&second, 1).await.unwrap());
    assert_eq!(php_float(&first.balance_float().await.unwrap()), -1.0);
    assert_eq!(php_float(&second.balance_float().await.unwrap()), 1.0);
    require_transfer(&second.force_transfer_float(&first, 1).await.unwrap());
    assert_eq!(php_float(&first.balance_float().await.unwrap()), 0.0);
    assert_eq!(php_float(&second.balance_float().await.unwrap()), 0.0);
    fixtures.finish().unwrap();
}

#[laravel::test(app = crate::support::create_app)]
async fn test_transfer_yourself(_app: laravel::Application) {
    let fixtures = crate::support::fixture_inputs::begin_case(
        "Bavix\\Wallet\\Test\\Units\\Domain\\WalletFloatTest::test_transfer_yourself",
    )
    .await
    .unwrap();

    let user = fixtures.user_float().await.unwrap();
    assert_eq!(php_float(&user.balance_float().await.unwrap()), 0.0);
    user.deposit_float(1).await.unwrap();
    user.transfer_float(&user, 1).await.unwrap();
    assert_eq!(user.balance_int().await.unwrap(), 100);
    user.withdraw_float(user.balance_float().await.unwrap())
        .await
        .unwrap();
    assert_eq!(user.balance_int().await.unwrap(), 0);
    fixtures.finish().unwrap();
}

#[laravel::test(app = crate::support::create_app)]
async fn test_balance_is_empty(_app: laravel::Application) {
    let fixtures = crate::support::fixture_inputs::begin_case(
        "Bavix\\Wallet\\Test\\Units\\Domain\\WalletFloatTest::test_balance_is_empty",
    )
    .await
    .unwrap();

    let scenario: Result<(), ScenarioError> = async {
        let user = fixtures.user_float().await?;
        assert_eq!(user.balance_int().await?, 0);
        user.withdraw_float(1).await?;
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
        "Bavix\\Wallet\\Test\\Units\\Domain\\WalletFloatTest::test_confirmed",
    )
    .await
    .unwrap();

    let user = fixtures.user_float().await.unwrap();
    assert_eq!(user.balance_int().await.unwrap(), 0);
    user.deposit_float(1).await.unwrap();
    assert_eq!(php_float(&user.balance_float().await.unwrap()), 1.0);
    user.withdraw_float_with_options(1, None, false)
        .await
        .unwrap();
    assert_eq!(php_float(&user.balance_float().await.unwrap()), 1.0);
    assert!(user.can_withdraw_float(1).await.unwrap());
    user.withdraw_float(1).await.unwrap();
    assert!(!user.can_withdraw_float(1).await.unwrap());
    user.force_withdraw_float(1).await.unwrap();
    assert_eq!(php_float(&user.balance_float().await.unwrap()), -1.0);
    user.deposit_float(1).await.unwrap();
    assert_eq!(php_float(&user.balance_float().await.unwrap()), 0.0);
    fixtures.finish().unwrap();
}

#[laravel::test(app = crate::support::create_app)]
async fn test_mantissa(_app: laravel::Application) {
    let fixtures = crate::support::fixture_inputs::begin_case(
        "Bavix\\Wallet\\Test\\Units\\Domain\\WalletFloatTest::test_mantissa",
    )
    .await
    .unwrap();

    let user = fixtures.user_float().await.unwrap();
    assert_eq!(user.balance_int().await.unwrap(), 0);
    user.deposit(1_000_000).await.unwrap();
    assert_eq!(user.balance_int().await.unwrap(), 1_000_000);
    assert_eq!(php_float(&user.balance_float().await.unwrap()), 10000.00);
    let transaction = user.withdraw_float(2556.72).await.unwrap();
    assert_eq!(transaction.amount_int(), -255672);
    assert_eq!(
        php_float(&transaction.amount_float().await.unwrap()),
        -2556.72
    );
    assert_eq!(transaction.transaction_type(), TransactionType::Withdraw);
    assert_eq!(user.balance_int().await.unwrap(), 1_000_000 - 255672);
    assert_eq!(php_float(&user.balance_float().await.unwrap()), 7443.28);
    let transaction = user.deposit_float(2556.72 * 2.0).await.unwrap();
    assert_eq!(transaction.amount_int(), 255672 * 2);
    assert_eq!(
        php_float(&transaction.amount_float().await.unwrap()),
        2556.72 * 2.0
    );
    assert_eq!(transaction.transaction_type(), TransactionType::Deposit);
    assert_eq!(user.balance_int().await.unwrap(), 1_000_000 + 255672);
    assert_eq!(
        php_float(&user.balance_float().await.unwrap()),
        10000.00 + 2556.72
    );
    fixtures.finish().unwrap();
}

#[laravel::test(app = crate::support::create_app)]
async fn test_update_transaction(_app: laravel::Application) {
    let fixtures = crate::support::fixture_inputs::begin_case(
        "Bavix\\Wallet\\Test\\Units\\Domain\\WalletFloatTest::test_update_transaction",
    )
    .await
    .unwrap();

    let user = fixtures.user_float().await.unwrap();
    assert_eq!(user.balance_int().await.unwrap(), 0);
    user.deposit(1_000_000).await.unwrap();
    assert_eq!(user.balance_int().await.unwrap(), 1_000_000);
    assert_eq!(php_float(&user.balance_float().await.unwrap()), 10000.00);
    let transaction = user.withdraw_float(2556.72).await.unwrap();
    assert_eq!(transaction.amount_int(), -255672);
    assert_eq!(
        php_float(&transaction.amount_float().await.unwrap()),
        -2556.72
    );
    assert_eq!(transaction.transaction_type(), TransactionType::Withdraw);
    transaction
        .set_transaction_type(TransactionType::Deposit)
        .unwrap();
    transaction.set_amount_float(2556.72).await.unwrap();
    assert!(transaction.save().await.unwrap());
    assert!(
        user.wallet()
            .await
            .unwrap()
            .refresh_balance()
            .await
            .unwrap()
    );
    assert_eq!(transaction.amount_int(), 255672);
    assert_eq!(
        php_float(&transaction.amount_float().await.unwrap()),
        2556.72
    );
    assert_eq!(transaction.transaction_type(), TransactionType::Deposit);
    assert_eq!(user.balance_int().await.unwrap(), 1_000_000 + 255672);
    assert_eq!(
        php_float(&user.balance_float().await.unwrap()),
        10000.00 + 2556.72
    );
    fixtures.finish().unwrap();
}

#[laravel::test(app = crate::support::create_app)]
async fn test_math_rounding(_app: laravel::Application) {
    let fixtures = crate::support::fixture_inputs::begin_case(
        "Bavix\\Wallet\\Test\\Units\\Domain\\WalletFloatTest::test_math_rounding",
    )
    .await
    .unwrap();

    let user = fixtures.user_float().await.unwrap();
    assert_eq!(user.balance_int().await.unwrap(), 0);
    user.deposit(1_000_000).await.unwrap();
    assert_eq!(user.balance_int().await.unwrap(), 1_000_000);
    assert_eq!(php_float(&user.balance_float().await.unwrap()), 10000.00);
    let transaction = user.withdraw_float(0.2 + 0.1).await.unwrap();
    assert_eq!(transaction.amount_int(), -30);
    assert_eq!(transaction.transaction_type(), TransactionType::Withdraw);
    let transaction = user.withdraw_float(0.2 + 0.105).await.unwrap();
    assert_eq!(transaction.amount_int(), -31);
    assert_eq!(transaction.transaction_type(), TransactionType::Withdraw);
    let transaction = user.withdraw_float(0.2 + 0.104).await.unwrap();
    assert_eq!(transaction.amount_int(), -30);
    assert_eq!(transaction.transaction_type(), TransactionType::Withdraw);
    fixtures.finish().unwrap();
}

#[laravel::test(app = crate::support::create_app)]
async fn test_ether(_app: laravel::Application) {
    let fixtures = crate::support::fixture_inputs::begin_case(
        "Bavix\\Wallet\\Test\\Units\\Domain\\WalletFloatTest::test_ether",
    )
    .await
    .unwrap();

    let user = fixtures.user_float().await.unwrap();
    assert_eq!(user.balance_int().await.unwrap(), 0);
    user.wallet().await.unwrap().set_decimal_places(18).unwrap();
    user.wallet().await.unwrap().save().await.unwrap();
    let math = jwallet::math::Math::from(
        laravel::resolve::<dyn jwallet::math::MathOperations>()
            .await
            .unwrap(),
    );
    user.deposit_float("545.8754855274419").await.unwrap();
    assert_eq!(user.balance().await.unwrap(), "545875485527441900000");
    assert_eq!(
        math.compare(user.balance_float().await.unwrap(), "545.8754855274419")
            .unwrap(),
        0
    );
    fixtures.finish().unwrap();
}

#[laravel::test(app = crate::support::create_app)]
async fn test_bitcoin(_app: laravel::Application) {
    let fixtures = crate::support::fixture_inputs::begin_case(
        "Bavix\\Wallet\\Test\\Units\\Domain\\WalletFloatTest::test_bitcoin",
    )
    .await
    .unwrap();

    let user = fixtures.user_float().await.unwrap();
    assert_eq!(user.balance_int().await.unwrap(), 0);
    user.wallet().await.unwrap().set_decimal_places(32).unwrap();
    user.wallet().await.unwrap().save().await.unwrap();
    let math = jwallet::math::Math::from(
        laravel::resolve::<dyn jwallet::math::MathOperations>()
            .await
            .unwrap(),
    );
    laravel::resolve::<jwallet::database::DatabaseService>()
        .await
        .unwrap()
        .transaction(async || {
            for _i in 0..256 {
                user.deposit_float("0.00000001").await?;
            }
            Ok(())
        })
        .await
        .unwrap();
    assert_eq!(
        user.balance().await.unwrap(),
        format!("256{}", "0".repeat(32 - 8))
    );
    assert_eq!(
        math.compare(user.balance_float().await.unwrap(), "0.00000256")
            .unwrap(),
        0
    );
    user.deposit(format!("256{}", "0".repeat(32)))
        .await
        .unwrap();
    user.deposit_float(format!("0.{}1", "0".repeat(31)))
        .await
        .unwrap();
    let balance_float = user.balance_float().await.unwrap();
    let (_q, r) = balance_float
        .split_once('.')
        .expect("source explode at decimal point");
    assert_eq!(
        i64::try_from(r.len()).unwrap(),
        user.wallet().await.unwrap().decimal_places()
    );
    assert_eq!(
        user.balance().await.unwrap(),
        "25600000256000000000000000000000001"
    );
    assert_eq!(
        user.balance_float().await.unwrap(),
        "256.00000256000000000000000000000001"
    );
    fixtures.finish().unwrap();
}

#[laravel::test(app = crate::support::create_app)]
async fn test_big_float(_app: laravel::Application) {
    let fixtures = crate::support::fixture_inputs::begin_case(
        "Bavix\\Wallet\\Test\\Units\\Domain\\WalletFloatTest::test_big_float",
    )
    .await
    .unwrap();

    let first = fixtures.user_float().await.unwrap();
    let second = fixtures.user_float().await.unwrap();
    assert_eq!(first.balance_int().await.unwrap(), 0);
    assert_eq!(second.balance_int().await.unwrap(), 0);
    first
        .force_transfer_float(&second, 6629944401_i64)
        .await
        .unwrap();
    assert_eq!(first.balance_int().await.unwrap(), -662994440100);
    assert_eq!(second.balance_int().await.unwrap(), 662994440100);
    fixtures.finish().unwrap();
}

#[laravel::test(app = crate::support::create_app)]
async fn test_bitcoin2(_app: laravel::Application) {
    let fixtures = crate::support::fixture_inputs::begin_case(
        "Bavix\\Wallet\\Test\\Units\\Domain\\WalletFloatTest::test_bitcoin2",
    )
    .await
    .unwrap();

    let mut user = fixtures.user_float().await.unwrap();
    assert_eq!(user.balance_int().await.unwrap(), 0);
    user.wallet().await.unwrap().set_decimal_places(8).unwrap();
    user.wallet().await.unwrap().save().await.unwrap();
    user.deposit_float(0.09699977).await.unwrap();
    user.wallet()
        .await
        .unwrap()
        .refresh_balance()
        .await
        .unwrap();
    user.refresh().await.unwrap();
    assert_eq!(php_float(&user.balance_float().await.unwrap()), 0.09699977);
    assert_eq!(user.balance_int().await.unwrap(), 9_699_977);
    fixtures.finish().unwrap();
}
