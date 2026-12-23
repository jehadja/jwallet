// Ported from bavix/laravel-wallet (MIT), commit 8d1b74ba3d24e98821fe4391633b7d910a91159a.
// Source: tests/Units/Domain/ConfirmTest.php.

use crate::support::{php_int, php_number_int, php_wallet_key_int};
use jwallet::bookkeeper::BookkeeperService;
use jwallet::regulator::RegulatorService;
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
async fn test_simple(_app: laravel::Application) {
    let fixtures = crate::support::fixture_inputs::begin_case(
        "Bavix\\Wallet\\Test\\Units\\Domain\\ConfirmTest::test_simple",
    )
    .await
    .unwrap();
    let buyer = fixtures.buyer().await.unwrap();
    let wallet = buyer.wallet().await.unwrap();
    assert_eq!(wallet.balance_int().await.unwrap(), 0);
    let transaction = wallet
        .deposit(1000, Some(serde_json::json!({"desc":"unconfirmed"})), false)
        .await
        .unwrap();
    assert!(php_wallet_key_int(transaction.key()) > 0);
    assert_eq!(wallet.balance_int().await.unwrap(), 0);
    assert!(!transaction.confirmed());
    wallet.confirm(&transaction).await.unwrap();
    assert_eq!(
        transaction.amount_int(),
        php_int(
            &laravel::resolve::<BookkeeperService>()
                .await
                .unwrap()
                .amount(&wallet)
                .await
                .unwrap()
        )
    );
    assert_eq!(
        transaction.amount_int(),
        php_int(
            &laravel::resolve::<RegulatorService>()
                .await
                .unwrap()
                .amount(&wallet)
                .await
                .unwrap()
        )
    );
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
    assert_eq!(
        transaction.amount_int(),
        wallet.balance_int().await.unwrap()
    );
    assert!(transaction.confirmed());
    fixtures.finish().unwrap();
}

#[laravel::test(app = crate::support::create_app)]
async fn test_safe(_app: laravel::Application) {
    let fixtures = crate::support::fixture_inputs::begin_case(
        "Bavix\\Wallet\\Test\\Units\\Domain\\ConfirmTest::test_safe",
    )
    .await
    .unwrap();
    let buyer = fixtures.buyer().await.unwrap();
    let wallet = buyer.wallet().await.unwrap();
    assert_eq!(wallet.balance_int().await.unwrap(), 0);
    let transaction = wallet
        .force_withdraw(1000, Some(serde_json::json!({"desc":"unconfirmed"})), false)
        .await
        .unwrap();
    assert_eq!(wallet.balance_int().await.unwrap(), 0);
    assert!(!transaction.confirmed());
    assert!(php_wallet_key_int(transaction.key()) > 0);
    wallet.safe_confirm(&transaction).await.unwrap();
    assert_eq!(wallet.balance_int().await.unwrap(), 0);
    assert!(!transaction.confirmed());
    fixtures.finish().unwrap();
}

#[laravel::test(app = crate::support::create_app)]
async fn test_safe_confirmed_invalid(_app: laravel::Application) {
    let fixtures = crate::support::fixture_inputs::begin_case(
        "Bavix\\Wallet\\Test\\Units\\Domain\\ConfirmTest::test_safe_confirmed_invalid",
    )
    .await
    .unwrap();
    let buyer = fixtures.buyer().await.unwrap();
    let wallet = buyer.wallet().await.unwrap();
    assert_eq!(wallet.balance_int().await.unwrap(), 0);
    let transaction = wallet
        .force_withdraw(1000, Some(serde_json::json!({"desc":"confirmed"})), true)
        .await
        .unwrap();
    assert_eq!(wallet.balance_int().await.unwrap(), -1000);
    assert!(transaction.confirmed());
    assert!(php_wallet_key_int(transaction.key()) > 0);
    assert!(wallet.safe_confirm(&transaction).await.unwrap());
    assert_eq!(wallet.balance_int().await.unwrap(), -1000);
    assert!(transaction.confirmed());
    fixtures.finish().unwrap();
}

#[laravel::test(app = crate::support::create_app)]
async fn test_safe_reset_confirm(_app: laravel::Application) {
    let fixtures = crate::support::fixture_inputs::begin_case(
        "Bavix\\Wallet\\Test\\Units\\Domain\\ConfirmTest::test_safe_reset_confirm",
    )
    .await
    .unwrap();
    let buyer = fixtures.buyer().await.unwrap();
    let wallet = buyer.wallet().await.unwrap();
    assert_eq!(wallet.balance_int().await.unwrap(), 0);
    let transaction = wallet
        .force_withdraw(1000, Some(serde_json::json!({"desc":"confirmed"})), true)
        .await
        .unwrap();
    assert_eq!(wallet.balance_int().await.unwrap(), -1000);
    assert!(transaction.confirmed());
    wallet.safe_reset_confirm(&transaction).await.unwrap();
    assert_eq!(
        php_int(
            &laravel::resolve::<BookkeeperService>()
                .await
                .unwrap()
                .amount(&wallet)
                .await
                .unwrap()
        ),
        0
    );
    assert_eq!(
        php_int(
            &laravel::resolve::<RegulatorService>()
                .await
                .unwrap()
                .amount(&wallet)
                .await
                .unwrap()
        ),
        0
    );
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
    assert_eq!(wallet.balance_int().await.unwrap(), 0);
    assert!(!transaction.confirmed());
    fixtures.finish().unwrap();
}

#[laravel::test(app = crate::support::create_app)]
async fn test_withdraw(_app: laravel::Application) {
    let fixtures = crate::support::fixture_inputs::begin_case(
        "Bavix\\Wallet\\Test\\Units\\Domain\\ConfirmTest::test_withdraw",
    )
    .await
    .unwrap();
    let buyer = fixtures.buyer().await.unwrap();
    let wallet = buyer.wallet().await.unwrap();
    wallet.deposit(100, None, true).await.unwrap();
    assert_eq!(wallet.balance_int().await.unwrap(), 100);
    let transaction = wallet
        .withdraw(50, Some(serde_json::json!({"desc":"unconfirmed"})), false)
        .await
        .unwrap();
    assert_eq!(wallet.balance_int().await.unwrap(), 100);
    assert!(!transaction.confirmed());
    fixtures.finish().unwrap();
}

#[laravel::test(app = crate::support::create_app)]
async fn test_force(_app: laravel::Application) {
    let fixtures = crate::support::fixture_inputs::begin_case(
        "Bavix\\Wallet\\Test\\Units\\Domain\\ConfirmTest::test_force",
    )
    .await
    .unwrap();
    let buyer = fixtures.buyer().await.unwrap();
    let wallet = buyer.wallet().await.unwrap();
    assert_eq!(wallet.balance_int().await.unwrap(), 0);
    let transaction = wallet
        .force_withdraw(1000, Some(serde_json::json!({"desc":"unconfirmed"})), false)
        .await
        .unwrap();
    assert_eq!(wallet.balance_int().await.unwrap(), 0);
    assert!(!transaction.confirmed());
    wallet.force_confirm(&transaction).await.unwrap();
    assert_eq!(
        transaction.amount_int(),
        wallet.balance_int().await.unwrap()
    );
    assert!(transaction.confirmed());
    fixtures.finish().unwrap();
}

#[laravel::test(app = crate::support::create_app)]
async fn test_force_confirmed_invalid(_app: laravel::Application) {
    let fixtures = crate::support::fixture_inputs::begin_case(
        "Bavix\\Wallet\\Test\\Units\\Domain\\ConfirmTest::test_force_confirmed_invalid",
    )
    .await
    .unwrap();
    let scenario: Result<(), ScenarioError> = async {
        let buyer = fixtures.buyer().await?;
        let wallet = buyer.wallet().await?;
        assert_eq!(wallet.balance_int().await?, 0);
        let transaction = wallet.force_withdraw(1000, None, true).await?;
        assert_eq!(wallet.balance_int().await?, -1000);
        assert!(transaction.confirmed());
        wallet.force_confirm(&transaction).await?;
        Ok(())
    }
    .await;
    fixtures.finish().unwrap();
    expect_domain(
        scenario.unwrap_err(),
        ErrorKind::ConfirmedInvalid,
        "4",
        "The transaction has already been confirmed",
    );
}

#[laravel::test(app = crate::support::create_app)]
async fn test_unconfirmed(_app: laravel::Application) {
    let fixtures = crate::support::fixture_inputs::begin_case(
        "Bavix\\Wallet\\Test\\Units\\Domain\\ConfirmTest::test_unconfirmed",
    )
    .await
    .unwrap();
    let buyer = fixtures.buyer().await.unwrap();
    let wallet = buyer.wallet().await.unwrap();
    assert_eq!(wallet.balance_int().await.unwrap(), 0);
    let transaction = wallet
        .force_withdraw(1000, Some(serde_json::json!({"desc":"confirmed"})), true)
        .await
        .unwrap();
    assert_eq!(wallet.balance_int().await.unwrap(), -1000);
    assert!(transaction.confirmed());
    wallet.reset_confirm(&transaction).await.unwrap();
    assert_eq!(wallet.balance_int().await.unwrap(), 0);
    assert!(!transaction.confirmed());
    fixtures.finish().unwrap();
}

#[laravel::test(app = crate::support::create_app)]
async fn test_confirmed_invalid(_app: laravel::Application) {
    let fixtures = crate::support::fixture_inputs::begin_case(
        "Bavix\\Wallet\\Test\\Units\\Domain\\ConfirmTest::test_confirmed_invalid",
    )
    .await
    .unwrap();
    let scenario: Result<(), ScenarioError> = async {
        let buyer = fixtures.buyer().await?;
        let wallet = buyer.wallet().await?;
        assert_eq!(wallet.balance_int().await?, 0);
        let transaction = wallet.deposit(1000, None, true).await?;
        assert_eq!(wallet.balance_int().await?, 1000);
        assert!(transaction.confirmed());
        wallet.confirm(&transaction).await?;
        Ok(())
    }
    .await;
    fixtures.finish().unwrap();
    expect_domain(
        scenario.unwrap_err(),
        ErrorKind::ConfirmedInvalid,
        "4",
        "The transaction has already been confirmed",
    );
}

#[laravel::test(app = crate::support::create_app)]
async fn test_unconfirmed_invalid(_app: laravel::Application) {
    let fixtures = crate::support::fixture_inputs::begin_case(
        "Bavix\\Wallet\\Test\\Units\\Domain\\ConfirmTest::test_unconfirmed_invalid",
    )
    .await
    .unwrap();
    let scenario: Result<(), ScenarioError> = async {
        let buyer = fixtures.buyer().await?;
        let wallet = buyer.wallet().await?;
        assert_eq!(wallet.balance_int().await?, 0);
        let transaction = wallet.deposit(1000, None, false).await?;
        assert_eq!(wallet.balance_int().await?, 0);
        assert!(!transaction.confirmed());
        wallet.reset_confirm(&transaction).await?;
        Ok(())
    }
    .await;
    fixtures.finish().unwrap();
    expect_domain(
        scenario.unwrap_err(),
        ErrorKind::UnconfirmedInvalid,
        "8",
        "Confirmation has already been reset",
    );
}

#[laravel::test(app = crate::support::create_app)]
async fn test_safe_unconfirmed(_app: laravel::Application) {
    let fixtures = crate::support::fixture_inputs::begin_case(
        "Bavix\\Wallet\\Test\\Units\\Domain\\ConfirmTest::test_safe_unconfirmed",
    )
    .await
    .unwrap();
    let buyer = fixtures.buyer().await.unwrap();
    let wallet = buyer.wallet().await.unwrap();
    assert_eq!(wallet.balance_int().await.unwrap(), 0);
    let transaction = wallet.deposit(1000, None, false).await.unwrap();
    assert_eq!(wallet.balance_int().await.unwrap(), 0);
    assert!(!transaction.confirmed());
    assert!(wallet.safe_reset_confirm(&transaction).await.unwrap());
    fixtures.finish().unwrap();
}

#[laravel::test(app = crate::support::create_app)]
async fn test_safe_unconfirmed_wallet_owner_invalid(_app: laravel::Application) {
    let fixtures = crate::support::fixture_inputs::begin_case(
        "Bavix\\Wallet\\Test\\Units\\Domain\\ConfirmTest::test_safe_unconfirmed_wallet_owner_invalid",
    )
    .await
    .unwrap();
    let buyer1 = fixtures.buyer().await.unwrap();
    let buyer2 = fixtures.buyer().await.unwrap();
    let wallet1 = buyer1.wallet().await.unwrap();
    let wallet2 = buyer2.wallet().await.unwrap();
    assert!(wallet1.save_or_fail().await.unwrap());
    assert!(wallet2.save_or_fail().await.unwrap());
    assert_eq!(wallet1.balance_int().await.unwrap(), 0);
    assert_eq!(wallet2.balance_int().await.unwrap(), 0);
    let transaction1 = wallet1.deposit(1000, None, true).await.unwrap();
    assert_eq!(wallet1.balance_int().await.unwrap(), 1000);
    assert!(transaction1.confirmed());
    assert!(!wallet2.safe_reset_confirm(&transaction1).await.unwrap());
    assert_eq!(wallet1.balance_int().await.unwrap(), 1000);
    assert!(transaction1.confirmed());
    fixtures.finish().unwrap();
}

#[laravel::test(app = crate::support::create_app)]
async fn test_wallet_owner_invalid(_app: laravel::Application) {
    let fixtures = crate::support::fixture_inputs::begin_case(
        "Bavix\\Wallet\\Test\\Units\\Domain\\ConfirmTest::test_wallet_owner_invalid",
    )
    .await
    .unwrap();
    let scenario: Result<(), ScenarioError> = async {
        let first = fixtures.buyer().await?;
        let second = fixtures.buyer().await?;
        let first_wallet = first.wallet().await?;
        let second_wallet = second.wallet().await?;
        assert_eq!(first_wallet.balance_int().await?, 0);
        let transaction = first_wallet
            .deposit(1000, Some(serde_json::json!({"desc":"unconfirmed"})), false)
            .await?;
        assert_eq!(first_wallet.balance_int().await?, 0);
        assert!(!transaction.confirmed());
        second_wallet.confirm(&transaction).await?;
        Ok(())
    }
    .await;
    fixtures.finish().unwrap();
    expect_domain(
        scenario.unwrap_err(),
        ErrorKind::WalletOwnerInvalid,
        "64",
        "You are not the owner of the wallet",
    );
}

#[laravel::test(app = crate::support::create_app)]
async fn test_force_wallet_owner_invalid(_app: laravel::Application) {
    let fixtures = crate::support::fixture_inputs::begin_case(
        "Bavix\\Wallet\\Test\\Units\\Domain\\ConfirmTest::test_force_wallet_owner_invalid",
    )
    .await
    .unwrap();
    let scenario: Result<(), ScenarioError> = async {
        let first = fixtures.buyer().await?;
        let second = fixtures.buyer().await?;
        let first_wallet = first.wallet().await?;
        let second_wallet = second.wallet().await?;
        assert_eq!(first_wallet.balance_int().await?, 0);
        let transaction = first_wallet
            .deposit(1000, Some(serde_json::json!({"desc":"unconfirmed"})), false)
            .await?;
        assert_eq!(first_wallet.balance_int().await?, 0);
        assert!(!transaction.confirmed());
        second_wallet.force_confirm(&transaction).await?;
        Ok(())
    }
    .await;
    fixtures.finish().unwrap();
    expect_domain(
        scenario.unwrap_err(),
        ErrorKind::WalletOwnerInvalid,
        "64",
        "You are not the owner of the wallet",
    );
}

#[laravel::test(app = crate::support::create_app)]
async fn test_user_confirm(_app: laravel::Application) {
    let fixtures = crate::support::fixture_inputs::begin_case(
        "Bavix\\Wallet\\Test\\Units\\Domain\\ConfirmTest::test_user_confirm",
    )
    .await
    .unwrap();
    use crate::support::user_confirm::UserConfirm;
    let user_confirm = fixtures.user_confirm().await.unwrap();
    let transaction = user_confirm
        .deposit_with_options(100, None, false)
        .await
        .unwrap();
    assert_eq!(
        transaction
            .wallet()
            .await
            .unwrap()
            .expect("source dereferences actual related wallet")
            .key(),
        user_confirm.wallet().await.unwrap().key()
    );
    assert_eq!(
        php_wallet_key_int(transaction.payable_key()),
        user_confirm.key()
    );
    let payable = transaction
        .payable()
        .await
        .unwrap()
        .expect("source type-checks actual payable model");
    assert!(payable.as_ref().as_any().is::<UserConfirm>());
    assert!(!transaction.confirmed());
    assert!(user_confirm.confirm(&transaction).await.unwrap());
    assert!(transaction.confirmed());
    fixtures.finish().unwrap();
}

#[laravel::test(app = crate::support::create_app)]
async fn test_confirm_without_wallet(_app: laravel::Application) {
    let fixtures = crate::support::fixture_inputs::begin_case(
        "Bavix\\Wallet\\Test\\Units\\Domain\\ConfirmTest::test_confirm_without_wallet",
    )
    .await
    .unwrap();

    let user_confirm = fixtures.user_confirm().await.unwrap();
    user_confirm.deposit(10000).await.unwrap();
    let transaction = user_confirm
        .withdraw_with_options(1000, None, false)
        .await
        .unwrap();
    assert!(!transaction.confirmed());
    assert_eq!(user_confirm.balance_int().await.unwrap(), 10000);
    assert!(
        transaction
            .wallet()
            .await
            .unwrap()
            .expect("source dereferences actual related wallet")
            .confirm(&transaction)
            .await
            .unwrap()
    );
    assert_eq!(user_confirm.balance_int().await.unwrap(), 9000);
    fixtures.finish().unwrap();
}

#[laravel::test(app = crate::support::create_app)]
async fn test_user_confirm_by_wallet(_app: laravel::Application) {
    let fixtures = crate::support::fixture_inputs::begin_case(
        "Bavix\\Wallet\\Test\\Units\\Domain\\ConfirmTest::test_user_confirm_by_wallet",
    )
    .await
    .unwrap();
    use crate::support::user_confirm::UserConfirm;
    let user_confirm = fixtures.user_confirm().await.unwrap();
    let transaction = user_confirm
        .wallet()
        .await
        .unwrap()
        .deposit(100, None, false)
        .await
        .unwrap();
    assert_eq!(
        transaction
            .wallet()
            .await
            .unwrap()
            .expect("source dereferences actual related wallet")
            .key(),
        user_confirm.wallet().await.unwrap().key()
    );
    assert_eq!(
        php_wallet_key_int(transaction.payable_key()),
        user_confirm.key()
    );
    let payable = transaction
        .payable()
        .await
        .unwrap()
        .expect("source type-checks actual payable model");
    assert!(payable.as_ref().as_any().is::<UserConfirm>());
    assert!(!transaction.confirmed());
    assert!(user_confirm.confirm(&transaction).await.unwrap());
    assert!(transaction.confirmed());
    assert!(user_confirm.reset_confirm(&transaction).await.unwrap());
    assert!(!transaction.confirmed());
    assert!(
        user_confirm
            .wallet()
            .await
            .unwrap()
            .confirm(&transaction)
            .await
            .unwrap()
    );
    assert!(transaction.confirmed());
    fixtures.finish().unwrap();
}

#[laravel::test(app = crate::support::create_app)]
async fn test_transaction_reset_confirm_wallet_owner_invalid(_app: laravel::Application) {
    let fixtures = crate::support::fixture_inputs::begin_case(
        "Bavix\\Wallet\\Test\\Units\\Domain\\ConfirmTest::test_transaction_reset_confirm_wallet_owner_invalid",
    )
    .await
    .unwrap();

    let scenario: Result<(), ScenarioError> = async {
        let user1 = fixtures.user().await?;
        let user2 = fixtures.user().await?;
        user1.deposit(1000).await?;
        assert_eq!(user1.balance_int().await?, 1000);
        let transfer = user1.transfer(&user2, 500).await?;
        user1
            .wallet()
            .await?
            .reset_confirm(
                transfer
                    .deposit()
                    .await?
                    .expect("source dereferences actual related transaction")
                    .as_ref(),
            )
            .await?;
        Ok(())
    }
    .await;
    fixtures.finish().unwrap();
    expect_domain(
        scenario.unwrap_err(),
        ErrorKind::WalletOwnerInvalid,
        "64",
        "You are not the owner of the wallet",
    );
}

#[laravel::test(app = crate::support::create_app)]
async fn test_transaction_reset_confirm_success(_app: laravel::Application) {
    let fixtures = crate::support::fixture_inputs::begin_case(
        "Bavix\\Wallet\\Test\\Units\\Domain\\ConfirmTest::test_transaction_reset_confirm_success",
    )
    .await
    .unwrap();

    let user1 = fixtures.user().await.unwrap();
    let user2 = fixtures.user().await.unwrap();
    user1.deposit(1000).await.unwrap();
    assert_eq!(user1.balance_int().await.unwrap(), 1000);
    laravel::resolve::<jwallet::database::DatabaseService>()
        .await
        .unwrap()
        .transaction(async || {
            let transfer = user1.transfer(&user2, 500).await?;
            assert!(
                user2
                    .wallet()
                    .await?
                    .reset_confirm(
                        transfer
                            .deposit()
                            .await?
                            .expect("source dereferences actual related transaction")
                            .as_ref()
                    )
                    .await?
            );
            Ok(())
        })
        .await
        .unwrap();
    let sum1 = user1
        .transactions()
        .await
        .unwrap()
        .sum_amount()
        .await
        .unwrap();
    let sum2 = user2
        .transactions()
        .await
        .unwrap()
        .sum_amount()
        .await
        .unwrap();
    assert_eq!(php_number_int(sum1), 500);
    assert_eq!(php_number_int(sum2), 500);
    assert_eq!(user1.balance_int().await.unwrap(), 500);
    assert_eq!(user2.balance_int().await.unwrap(), 0);
    fixtures.finish().unwrap();
}
