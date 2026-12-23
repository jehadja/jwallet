// Ported from bavix/laravel-wallet (MIT), commit 8d1b74ba3d24e98821fe4391633b7d910a91159a.
// Source: tests/Units/Domain/MultiWalletTest.php; no unported source method is ignored.
use crate::support::user_multi::UserMulti;
use crate::support::{php_float, php_int};
use jwallet::{
    Error, ErrorKind,
    models::{Wallet, WalletTarget},
    records::{AttributeValue, Attributes},
    transfer::TransferStatus,
};
use std::sync::Arc;
type ScenarioError = Box<dyn std::error::Error + Send + Sync>;
fn name(value: &str) -> Attributes {
    vec![("name".to_owned(), AttributeValue::Text(value.to_owned()))]
}
fn require_wallet(_: &Arc<Wallet>) {}
fn require_transaction(_: &Arc<jwallet::models::Transaction>) {}
fn require_transfer(_: &Arc<jwallet::models::Transfer>) {}
async fn default_slug() -> Result<String, ScenarioError> {
    Ok(laravel::resolve::<jwallet::config::WalletConfigure>()
        .await?
        .default_wallet_slug()?)
}
fn expect_error(
    failure: ScenarioError,
    kind: ErrorKind,
    code: Option<&str>,
    message: Option<&str>,
) {
    let error = failure
        .downcast_ref::<Error>()
        .expect("source error identity, not unrelated native transport failure");
    assert_eq!(error.kind(), kind);
    if let Some(code) = code {
        assert_eq!(error.code(), code);
    }
    if let Some(message) = message {
        assert!(crate::support::php_message_strict_pattern(
            message,
            error.message()
        ));
    }
}

#[laravel::test(app=crate::support::create_app)]
async fn test_create_default(_app: laravel::Application) {
    let fixtures = crate::support::fixture_inputs::begin_case(
        "Bavix\\Wallet\\Test\\Units\\Domain\\MultiWalletTest::test_create_default",
    )
    .await
    .unwrap();
    let slug = default_slug().await.unwrap();
    let user = fixtures.user_multi().await.unwrap();
    assert!(user.get_wallet(&slug).await.unwrap().is_none());
    let wallet = user
        .create_wallet(vec![
            ("name".into(), AttributeValue::Text("Simple".into())),
            ("slug".into(), AttributeValue::Text(slug)),
        ])
        .await
        .unwrap();
    require_wallet(&wallet);
    require_wallet(&user.wallet().await.unwrap());
    assert_eq!(user.wallet().await.unwrap().key(), wallet.key());
    fixtures.finish().unwrap();
}

#[laravel::test(app=crate::support::create_app)]
async fn test_only_created_wallets(_app: laravel::Application) {
    let fixtures = crate::support::fixture_inputs::begin_case(
        "Bavix\\Wallet\\Test\\Units\\Domain\\MultiWalletTest::test_only_created_wallets",
    )
    .await
    .unwrap();
    let user = fixtures.user_multi().await.unwrap();
    let slugs = ["dollar", "euro", "ruble"];
    for slug in slugs {
        assert!(user.get_wallet(slug).await.unwrap().is_none());
        let mut title = slug.to_owned();
        title.get_mut(0..1).unwrap().make_ascii_uppercase();
        let wallet = user
            .create_wallet(vec![
                ("name".into(), AttributeValue::Text(title)),
                ("slug".into(), AttributeValue::Text(slug.into())),
            ])
            .await
            .unwrap();
        require_wallet(&wallet);
        assert_eq!(wallet.slug(), slug);
        require_transaction(&wallet.deposit(1000, None, true).await.unwrap());
    }
    let mut actual: Vec<_> = user
        .loaded_wallets()
        .await
        .unwrap()
        .iter()
        .map(|wallet| wallet.slug())
        .collect();
    let mut expected: Vec<_> = slugs.iter().map(|slug| slug.to_string()).collect();
    actual.sort();
    expected.sort();
    assert_eq!(actual, expected); // Original assertEqualsCanonicalizing only.
    assert_eq!(
        user.wallets().await.unwrap().get().await.unwrap().len(),
        slugs.len()
    );
    for wallet in user.wallets().await.unwrap().get().await.unwrap() {
        assert_eq!(wallet.balance_int().await.unwrap(), 1000);
        assert!(slugs.contains(&wallet.slug().as_str()));
    }
    fixtures.finish().unwrap();
}

#[laravel::test(app=crate::support::create_app)]
async fn test_deposit(_app: laravel::Application) {
    let fixtures = crate::support::fixture_inputs::begin_case(
        "Bavix\\Wallet\\Test\\Units\\Domain\\MultiWalletTest::test_deposit",
    )
    .await
    .unwrap();
    let mut user = fixtures.user_multi().await.unwrap();
    assert!(!user.has_wallet("deposit").await.unwrap());
    let wallet = user.create_wallet(name("Deposit")).await.unwrap();
    assert!(user.has_wallet("deposit").await.unwrap());
    assert_eq!(user.balance_int().await.unwrap(), 0);
    assert_eq!(wallet.balance_int().await.unwrap(), 0);
    wallet.deposit(10, None, true).await.unwrap();
    assert_eq!(user.balance_int().await.unwrap(), 0);
    assert_eq!(wallet.balance_int().await.unwrap(), 10);
    wallet.deposit(125, None, true).await.unwrap();
    assert_eq!(user.balance_int().await.unwrap(), 0);
    assert_eq!(wallet.balance_int().await.unwrap(), 135);
    wallet.deposit(865, None, true).await.unwrap();
    assert_eq!(user.balance_int().await.unwrap(), 0);
    assert_eq!(wallet.balance_int().await.unwrap(), 1000);
    assert_eq!(user.transactions().await.unwrap().count().await.unwrap(), 3);
    wallet
        .withdraw(wallet.balance_int().await.unwrap(), None, true)
        .await
        .unwrap();
    assert_eq!(user.balance_int().await.unwrap(), 0);
    assert_eq!(wallet.balance_int().await.unwrap(), 0);
    let transaction = wallet.deposit_float(10.10, None, true).await.unwrap();
    assert_eq!(user.balance_int().await.unwrap(), 0);
    assert_eq!(wallet.balance_int().await.unwrap(), 1010);
    assert_eq!(php_float(&wallet.balance_float().await.unwrap()), 10.10);
    user.refresh().await.unwrap();
    assert!(
        transaction
            .wallet()
            .await
            .unwrap()
            .expect("source dereferences actual related wallet")
            .is_same(user.get_wallet("deposit").await.unwrap().as_deref())
    );
    assert_eq!(
        user.get_wallet("deposit")
            .await
            .unwrap()
            .as_ref()
            .map(|found| found.is_same(Some(&wallet))),
        Some(true)
    );
    assert!(wallet.is_same(user.get_wallet("deposit").await.unwrap().as_deref()));
    wallet
        .withdraw_float(wallet.balance_float().await.unwrap(), None, true)
        .await
        .unwrap();
    assert_eq!(php_float(&wallet.balance_float().await.unwrap()), 0.0);
    fixtures.finish().unwrap();
}

#[laravel::test(app=crate::support::create_app)]
async fn test_deposit_float(_app: laravel::Application) {
    let fixtures = crate::support::fixture_inputs::begin_case(
        "Bavix\\Wallet\\Test\\Units\\Domain\\MultiWalletTest::test_deposit_float",
    )
    .await
    .unwrap();
    let user_init = fixtures.user_multi().await.unwrap();
    let wallet = user_init
        .create_wallet(vec![
            (
                "name".into(),
                AttributeValue::Text("my-simple-wallet".into()),
            ),
            (
                "slug".into(),
                AttributeValue::Text(user_init.key().to_string()),
            ),
        ])
        .await
        .unwrap();
    wallet.deposit_float(100.1, None, true).await.unwrap();
    assert_eq!(php_float(&wallet.balance_float().await.unwrap()), 100.1);
    assert_eq!(wallet.balance_int().await.unwrap(), 10010);
    wallet
        .withdraw_float(wallet.balance_float().await.unwrap(), None, true)
        .await
        .unwrap();
    assert_eq!(php_float(&wallet.balance_float().await.unwrap()), 0.0);
    let user_find = UserMulti::find(user_init.key()).await.unwrap().unwrap();
    assert!(user_init.is_same(&user_find));
    assert!(
        user_find
            .has_wallet(&user_init.key().to_string())
            .await
            .unwrap()
    );
    let wallet = user_find
        .get_wallet_or_fail(&user_init.key().to_string())
        .await
        .unwrap();
    wallet.deposit_float(100.1, None, true).await.unwrap();
    assert_eq!(php_float(&wallet.balance_float().await.unwrap()), 100.1);
    assert_eq!(wallet.balance_int().await.unwrap(), 10010);
    wallet
        .withdraw_float(wallet.balance_float().await.unwrap(), None, true)
        .await
        .unwrap();
    assert_eq!(php_float(&wallet.balance_float().await.unwrap()), 0.0);
    fixtures.finish().unwrap();
}

#[laravel::test(app=crate::support::create_app)]
async fn test_get_wallet_or_fail_error(_app: laravel::Application) {
    let fixtures = crate::support::fixture_inputs::begin_case(
        "Bavix\\Wallet\\Test\\Units\\Domain\\MultiWalletTest::test_get_wallet_or_fail_error",
    )
    .await
    .unwrap();
    let user_multi = fixtures.user_multi().await.unwrap();
    assert_eq!(user_multi.balance_int().await.unwrap(), 0);
    let scenario: Result<(), ScenarioError> = async {
        user_multi
            .get_wallet_or_fail(&default_slug().await?)
            .await?;
        Ok(())
    }
    .await;
    fixtures.finish().unwrap();
    expect_error(scenario.unwrap_err(), ErrorKind::ModelNotFound, None, None);
}

#[laravel::test(app=crate::support::create_app)]
async fn test_get_wallet_or_fail_success(_app: laravel::Application) {
    let fixtures = crate::support::fixture_inputs::begin_case(
        "Bavix\\Wallet\\Test\\Units\\Domain\\MultiWalletTest::test_get_wallet_or_fail_success",
    )
    .await
    .unwrap();
    let user_multi = fixtures.user_multi().await.unwrap();
    assert_eq!(user_multi.balance_int().await.unwrap(), 0);
    let uuid = user_multi.wallet().await.unwrap().uuid();
    user_multi.deposit(1).await.unwrap();
    let wallet_result = user_multi
        .get_wallet_or_fail(&default_slug().await.unwrap())
        .await
        .unwrap();
    assert_eq!(wallet_result.uuid(), uuid);
    fixtures.finish().unwrap();
}

#[laravel::test(app=crate::support::create_app)]
async fn test_transfer_wallet_not_exists(_app: laravel::Application) {
    let fixtures = crate::support::fixture_inputs::begin_case(
        "Bavix\\Wallet\\Test\\Units\\Domain\\MultiWalletTest::test_transfer_wallet_not_exists",
    )
    .await
    .unwrap();
    let scenario: Result<(), ScenarioError> = async {
        let user_multi = fixtures.user_multi().await?;
        user_multi
            .get_wallet_or_fail(&default_slug().await?)
            .await?;
        Ok(())
    }
    .await;
    fixtures.finish().unwrap();
    expect_error(
        scenario.unwrap_err(),
        ErrorKind::ModelNotFound,
        Some("2048"),
        None,
    );
}

#[laravel::test(app=crate::support::create_app)]
async fn test_invalid_deposit(_app: laravel::Application) {
    let fixtures = crate::support::fixture_inputs::begin_case(
        "Bavix\\Wallet\\Test\\Units\\Domain\\MultiWalletTest::test_invalid_deposit",
    )
    .await
    .unwrap();
    let scenario: Result<(), ScenarioError> = async {
        let user = fixtures.user_multi().await?;
        let wallet = user.create_wallet(name("deposit")).await?;
        wallet.deposit(-1, None, true).await?;
        Ok(())
    }
    .await;
    fixtures.finish().unwrap();
    expect_error(
        scenario.unwrap_err(),
        ErrorKind::AmountInvalid,
        Some("1"),
        Some("The price should be positive"),
    );
}

#[laravel::test(app=crate::support::create_app)]
async fn test_withdraw(_app: laravel::Application) {
    let fixtures = crate::support::fixture_inputs::begin_case(
        "Bavix\\Wallet\\Test\\Units\\Domain\\MultiWalletTest::test_withdraw",
    )
    .await
    .unwrap();
    let scenario: Result<(), ScenarioError> = async {
        let user = fixtures.user_multi().await?;
        let wallet = user.create_wallet(name("deposit")).await?;
        assert_eq!(wallet.balance_int().await?, 0);
        wallet.deposit(100, None, true).await?;
        assert_eq!(wallet.balance_int().await?, 100);
        wallet.withdraw(10, None, true).await?;
        assert_eq!(wallet.balance_int().await?, 90);
        wallet.withdraw(81, None, true).await?;
        assert_eq!(wallet.balance_int().await?, 9);
        wallet.withdraw(9, None, true).await?;
        assert_eq!(wallet.balance_int().await?, 0);
        wallet.withdraw(1, None, true).await?;
        Ok(())
    }
    .await;
    fixtures.finish().unwrap();
    expect_error(
        scenario.unwrap_err(),
        ErrorKind::BalanceIsEmpty,
        Some("2"),
        Some("Wallet is empty"),
    );
}

#[laravel::test(app=crate::support::create_app)]
async fn test_wallet_transactions(_app: laravel::Application) {
    let fixtures = crate::support::fixture_inputs::begin_case(
        "Bavix\\Wallet\\Test\\Units\\Domain\\MultiWalletTest::test_wallet_transactions",
    )
    .await
    .unwrap();
    let user = fixtures.user_multi().await.unwrap();
    let usd = user.create_wallet(name("USD")).await.unwrap();
    let eur = user.create_wallet(name("EUR")).await.unwrap();
    usd.deposit(100, None, true).await.unwrap();
    eur.deposit(200, None, true).await.unwrap();
    eur.withdraw(50, None, true).await.unwrap();
    assert_eq!(user.transactions().await.unwrap().count().await.unwrap(), 3);
    assert_eq!(
        user.wallet()
            .await
            .unwrap()
            .transactions()
            .await
            .unwrap()
            .count()
            .await
            .unwrap(),
        3
    );
    assert_eq!(usd.transactions().await.unwrap().count().await.unwrap(), 3);
    assert_eq!(eur.transactions().await.unwrap().count().await.unwrap(), 3);
    assert_eq!(
        user.wallet_transactions()
            .await
            .unwrap()
            .count()
            .await
            .unwrap(),
        0
    );
    assert_eq!(
        user.wallet()
            .await
            .unwrap()
            .wallet_transactions()
            .await
            .unwrap()
            .count()
            .await
            .unwrap(),
        0
    );
    assert_eq!(
        usd.wallet_transactions()
            .await
            .unwrap()
            .count()
            .await
            .unwrap(),
        1
    );
    assert_eq!(
        eur.wallet_transactions()
            .await
            .unwrap()
            .count()
            .await
            .unwrap(),
        2
    );
    fixtures.finish().unwrap();
}

#[laravel::test(app=crate::support::create_app)]
async fn test_invalid_withdraw(_app: laravel::Application) {
    let fixtures = crate::support::fixture_inputs::begin_case(
        "Bavix\\Wallet\\Test\\Units\\Domain\\MultiWalletTest::test_invalid_withdraw",
    )
    .await
    .unwrap();
    let scenario: Result<(), ScenarioError> = async {
        let user = fixtures.user_multi().await?;
        let wallet = user.create_wallet(name("deposit")).await?;
        wallet.withdraw(-1, None, true).await?;
        Ok(())
    }
    .await;
    fixtures.finish().unwrap();
    expect_error(
        scenario.unwrap_err(),
        ErrorKind::BalanceIsEmpty,
        Some("2"),
        Some("Wallet is empty"),
    );
}

#[laravel::test(app=crate::support::create_app)]
async fn test_transfer(_app: laravel::Application) {
    let fixtures = crate::support::fixture_inputs::begin_case(
        "Bavix\\Wallet\\Test\\Units\\Domain\\MultiWalletTest::test_transfer",
    )
    .await
    .unwrap();
    let first = fixtures.user_multi().await.unwrap();
    let second = fixtures.user_multi().await.unwrap();
    let first_wallet = first.create_wallet(name("deposit")).await.unwrap();
    let second_wallet = second.create_wallet(name("deposit")).await.unwrap();
    assert_ne!(first.key(), second.key());
    assert_ne!(first_wallet.key(), second_wallet.key());
    assert_eq!(first_wallet.balance_int().await.unwrap(), 0);
    assert_eq!(second_wallet.balance_int().await.unwrap(), 0);
    first_wallet.deposit(100, None, true).await.unwrap();
    assert_eq!(first_wallet.balance_int().await.unwrap(), 100);
    second_wallet.deposit(100, None, true).await.unwrap();
    assert_eq!(second_wallet.balance_int().await.unwrap(), 100);
    let transfer = first_wallet
        .transfer(WalletTarget::Wallet(&second_wallet), 100, None)
        .await
        .unwrap();
    assert_eq!(first.balance_int().await.unwrap(), 0);
    assert_eq!(first_wallet.balance_int().await.unwrap(), 0);
    assert_eq!(second.balance_int().await.unwrap(), 0);
    assert_eq!(second_wallet.balance_int().await.unwrap(), 200);
    assert_eq!(transfer.status(), TransferStatus::Transfer);
    let transfer = second_wallet
        .transfer(WalletTarget::Wallet(&first_wallet), 100, None)
        .await
        .unwrap();
    assert_eq!(second_wallet.balance_int().await.unwrap(), 100);
    assert_eq!(first_wallet.balance_int().await.unwrap(), 100);
    assert_eq!(transfer.status(), TransferStatus::Transfer);
    let transfer = second_wallet
        .transfer(WalletTarget::Wallet(&first_wallet), 100, None)
        .await
        .unwrap();
    assert_eq!(second_wallet.balance_int().await.unwrap(), 0);
    assert_eq!(first_wallet.balance_int().await.unwrap(), 200);
    assert_eq!(transfer.status(), TransferStatus::Transfer);
    first_wallet
        .withdraw(first_wallet.balance_int().await.unwrap(), None, true)
        .await
        .unwrap();
    assert_eq!(first_wallet.balance_int().await.unwrap(), 0);
    assert!(
        first_wallet
            .safe_transfer(WalletTarget::Wallet(&second_wallet), 100, None)
            .await
            .unwrap()
            .is_none()
    );
    assert_eq!(first_wallet.balance_int().await.unwrap(), 0);
    assert_eq!(second_wallet.balance_int().await.unwrap(), 0);
    let transfer = first_wallet
        .force_transfer(WalletTarget::Wallet(&second_wallet), 100, None)
        .await
        .unwrap();
    require_transfer(&transfer);
    assert_eq!(first_wallet.balance_int().await.unwrap(), -100);
    assert_eq!(second_wallet.balance_int().await.unwrap(), 100);
    assert_eq!(transfer.status(), TransferStatus::Transfer);
    let transfer = second_wallet
        .force_transfer(WalletTarget::Wallet(&first_wallet), 100, None)
        .await
        .unwrap();
    require_transfer(&transfer);
    assert_eq!(first_wallet.balance_int().await.unwrap(), 0);
    assert_eq!(second_wallet.balance_int().await.unwrap(), 0);
    assert_eq!(transfer.status(), TransferStatus::Transfer);
    fixtures.finish().unwrap();
}

#[laravel::test(app=crate::support::create_app)]
async fn test_transfer_yourself(_app: laravel::Application) {
    let fixtures = crate::support::fixture_inputs::begin_case(
        "Bavix\\Wallet\\Test\\Units\\Domain\\MultiWalletTest::test_transfer_yourself",
    )
    .await
    .unwrap();
    let user = fixtures.user_multi().await.unwrap();
    let wallet = user.create_wallet(name("deposit")).await.unwrap();
    assert_eq!(wallet.balance_int().await.unwrap(), 0);
    wallet.deposit(100, None, true).await.unwrap();
    wallet
        .transfer(WalletTarget::Wallet(&wallet), 100, None)
        .await
        .unwrap();
    assert_eq!(wallet.balance_int().await.unwrap(), 100);
    wallet
        .withdraw(wallet.balance_int().await.unwrap(), None, true)
        .await
        .unwrap();
    assert_eq!(wallet.balance_int().await.unwrap(), 0);
    fixtures.finish().unwrap();
}

#[laravel::test(app=crate::support::create_app)]
async fn test_balance_is_empty(_app: laravel::Application) {
    let fixtures = crate::support::fixture_inputs::begin_case(
        "Bavix\\Wallet\\Test\\Units\\Domain\\MultiWalletTest::test_balance_is_empty",
    )
    .await
    .unwrap();
    let scenario: Result<(), ScenarioError> = async {
        let user = fixtures.user_multi().await?;
        let wallet = user.create_wallet(name("deposit")).await?;
        assert_eq!(wallet.balance_int().await?, 0);
        wallet.withdraw(1, None, true).await?;
        Ok(())
    }
    .await;
    fixtures.finish().unwrap();
    expect_error(
        scenario.unwrap_err(),
        ErrorKind::BalanceIsEmpty,
        Some("2"),
        Some("Wallet is empty"),
    );
}

#[laravel::test(app=crate::support::create_app)]
async fn test_confirmed(_app: laravel::Application) {
    let fixtures = crate::support::fixture_inputs::begin_case(
        "Bavix\\Wallet\\Test\\Units\\Domain\\MultiWalletTest::test_confirmed",
    )
    .await
    .unwrap();
    let user = fixtures.user_multi().await.unwrap();
    let wallet = user.create_wallet(name("deposit")).await.unwrap();
    assert_eq!(wallet.balance_int().await.unwrap(), 0);
    wallet.deposit(1, None, true).await.unwrap();
    assert_eq!(wallet.balance_int().await.unwrap(), 1);
    wallet.withdraw(1, None, false).await.unwrap();
    assert_eq!(wallet.balance_int().await.unwrap(), 1);
    wallet.withdraw(1, None, true).await.unwrap();
    assert_eq!(wallet.balance_int().await.unwrap(), 0);
    fixtures.finish().unwrap();
}

#[laravel::test(app=crate::support::create_app)]
async fn test_wallet_unique(_app: laravel::Application) {
    let fixtures = crate::support::fixture_inputs::begin_case(
        "Bavix\\Wallet\\Test\\Units\\Domain\\MultiWalletTest::test_wallet_unique",
    )
    .await
    .unwrap();
    let scenario: Result<(), ScenarioError> = async {
        let user = fixtures.user_multi().await?;
        user.create_wallet(name("deposit")).await?;
        user.create_wallet(name("deposit")).await?;
        Ok(())
    }
    .await;
    fixtures.finish().unwrap();
    expect_error(scenario.unwrap_err(), ErrorKind::Query, None, None);
}

#[laravel::test(app=crate::support::create_app)]
async fn test_get_wallet(_app: laravel::Application) {
    let fixtures = crate::support::fixture_inputs::begin_case(
        "Bavix\\Wallet\\Test\\Units\\Domain\\MultiWalletTest::test_get_wallet",
    )
    .await
    .unwrap();
    let user = fixtures.user_multi().await.unwrap();
    let first_wallet = user
        .create_wallet(vec![
            ("name".into(), AttributeValue::Text("My Test".into())),
            ("slug".into(), AttributeValue::Text("test".into())),
        ])
        .await
        .unwrap();
    let second_wallet = user.get_wallet_or_fail("test").await.unwrap();
    assert_eq!(second_wallet.key(), first_wallet.key());
    let uuid = laravel::resolve::<dyn jwallet::identifier::IdentifierFactoryService>()
        .await
        .unwrap()
        .generate()
        .unwrap();
    let test2 = user
        .wallets()
        .await
        .unwrap()
        .create(vec![
            ("name".into(), AttributeValue::Text("Test2".into())),
            ("uuid".into(), AttributeValue::Text(uuid.clone())),
        ])
        .await
        .unwrap();
    require_wallet(&test2.refresh().await.unwrap());
    assert_eq!(test2.uuid(), uuid);
    assert_eq!(
        test2.key(),
        user.get_wallet("test2")
            .await
            .unwrap()
            .map(|wallet| wallet.key())
            .unwrap_or(None)
    );
    assert!(
        user.wallets()
            .await
            .unwrap()
            .where_uuid(&uuid)
            .first()
            .await
            .unwrap()
            .is_some()
    );
    assert_eq!(
        user.balance().await.unwrap(),
        user.wallet().await.unwrap().balance().await.unwrap()
    );
    fixtures.finish().unwrap();
}

#[laravel::test(app=crate::support::create_app)]
async fn test_get_wallet_optimize(_app: laravel::Application) {
    let fixtures = crate::support::fixture_inputs::begin_case(
        "Bavix\\Wallet\\Test\\Units\\Domain\\MultiWalletTest::test_get_wallet_optimize",
    )
    .await
    .unwrap();
    let user = fixtures.user_multi().await.unwrap();
    let names: Vec<_> = ('a'..='z').map(|name| name.to_string()).collect();
    for item in &names {
        user.create_wallet(name(item)).await.unwrap();
    }
    user.load_wallets().await.unwrap();
    let mut ids = Vec::new();
    let mut uuids = Vec::new();
    for item in &names {
        let wallet = user.get_wallet_or_fail(item).await.unwrap();
        assert_eq!(wallet.name(), *item);
        uuids.push(wallet.uuid());
        ids.push(wallet.key());
    }
    uuids.sort();
    uuids.dedup();
    // PHP array_unique stringifies these integer keys; exact typed keys are preserved in the inputs.
    let mut unique_ids = Vec::new();
    for key in ids {
        let key = match key {
            None => String::new(),
            Some(jwallet::state::WalletKey::Integer(key)) => key.to_string(),
            Some(jwallet::state::WalletKey::Text(key)) => key,
        };
        if !unique_ids.contains(&key) {
            unique_ids.push(key);
        }
    }
    assert_eq!(uuids.len(), names.len());
    assert_eq!(unique_ids.len(), names.len());
    fixtures.finish().unwrap();
}

#[laravel::test(app=crate::support::create_app)]
async fn test_decimal_places(_app: laravel::Application) {
    let fixtures = crate::support::fixture_inputs::begin_case(
        "Bavix\\Wallet\\Test\\Units\\Domain\\MultiWalletTest::test_decimal_places",
    )
    .await
    .unwrap();
    let slug = default_slug().await.unwrap();
    let user = fixtures.user_multi().await.unwrap();
    assert!(user.get_wallet(&slug).await.unwrap().is_none());
    let wallet = user
        .create_wallet(vec![
            ("name".into(), AttributeValue::Text("Simple".into())),
            ("slug".into(), AttributeValue::Text(slug)),
            ("decimal_places".into(), AttributeValue::Integer(6)),
        ])
        .await
        .unwrap();
    require_wallet(&wallet);
    require_wallet(&user.wallet().await.unwrap());
    assert_eq!(user.wallet().await.unwrap().key(), wallet.key());
    user.deposit(1_000_000_000).await.unwrap();
    assert_eq!(php_float(&wallet.balance_float().await.unwrap()), 1000.0);
    fixtures.finish().unwrap();
}

#[laravel::test(app=crate::support::create_app)]
async fn test_multi_wallet_transaction_state(_app: laravel::Application) {
    let fixtures = crate::support::fixture_inputs::begin_case(
        "Bavix\\Wallet\\Test\\Units\\Domain\\MultiWalletTest::test_multi_wallet_transaction_state",
    )
    .await
    .unwrap();
    let user = fixtures.user_multi().await.unwrap();
    let mut wallets = Vec::new();
    for item in 1..=10 {
        wallets.push(
            user.create_wallet(name(&format!("index{item}")))
                .await
                .unwrap(),
        );
    }
    assert_eq!(wallets.len(), 10);
    for wallet in &wallets {
        assert_eq!(
            php_int(
                &laravel::resolve::<jwallet::regulator::RegulatorService>()
                    .await
                    .unwrap()
                    .diff(wallet)
                    .unwrap()
            ),
            0
        );
    }
    let attempted: Result<(), ScenarioError> = async {
        laravel::resolve::<jwallet::database::DatabaseService>()
            .await
            .map_err(Error::from_framework_transport)?
            .transaction(async || {
                for (key, wallet) in wallets.iter().enumerate() {
                    let key = i64::try_from(key).unwrap();
                    wallet.deposit(1000 + key, None, true).await?;
                    wallet.withdraw(100, None, true).await?;
                    wallet.deposit(50, None, true).await?;
                    let value = 950 + key;
                    assert_eq!(wallet.balance_int().await?, value);
                    assert_eq!(
                        php_int(
                            &laravel::resolve::<jwallet::regulator::RegulatorService>()
                                .await
                                .map_err(Error::from_framework_transport)?
                                .amount(wallet)
                                .await?
                        ),
                        value
                    );
                    assert_eq!(
                        php_int(
                            &laravel::resolve::<jwallet::bookkeeper::BookkeeperService>()
                                .await
                                .map_err(Error::from_framework_transport)?
                                .amount(wallet)
                                .await?
                        ),
                        0
                    );
                }
                let wallet = wallets
                    .first()
                    .expect("source reset returns actual wallet object");
                require_wallet(wallet);
                wallet.withdraw(1000, None, true).await?;
                Ok(())
            })
            .await?;
        Ok(())
    }
    .await;
    // Source catch is LIMITED to InsufficientFunds and later asserts the captured instance.
    let insufficient_funds = match attempted {
        Err(failure) => {
            let error = failure.downcast_ref::<Error>().expect(
                "source catch accepts only actual InsufficientFunds, not native transport failure",
            );
            if error.kind() != ErrorKind::InsufficientFunds {
                panic!("unexpected uncaught source error: {error:?}");
            }
            assert_eq!(error.code(), "16");
            Some(error.clone())
        }
        Ok(()) => None,
    };
    assert_eq!(
        insufficient_funds
            .expect("source InsufficientFunds instance is required")
            .kind(),
        ErrorKind::InsufficientFunds
    );
    for wallet in wallets {
        assert_eq!(wallet.balance_int().await.unwrap(), 0);
        assert_eq!(
            php_int(
                &laravel::resolve::<jwallet::regulator::RegulatorService>()
                    .await
                    .unwrap()
                    .diff(&wallet)
                    .unwrap()
            ),
            0
        );
        assert_eq!(
            php_int(
                &laravel::resolve::<jwallet::bookkeeper::BookkeeperService>()
                    .await
                    .unwrap()
                    .amount(&wallet)
                    .await
                    .unwrap()
            ),
            0
        );
    }
    fixtures.finish().unwrap();
}

#[laravel::test(app=crate::support::create_app)]
async fn test_user_cashier(_app: laravel::Application) {
    let fixtures = crate::support::fixture_inputs::begin_case(
        "Bavix\\Wallet\\Test\\Units\\Domain\\MultiWalletTest::test_user_cashier",
    )
    .await
    .unwrap();
    use jwallet::models::TransactionType;
    let user = fixtures.user_cashier().await.unwrap();
    let default = user.wallet().await.unwrap();
    assert_eq!(default.balance_int().await.unwrap(), 0);
    let transaction = default.deposit(100, None, true).await.unwrap();
    assert_eq!(transaction.transaction_type(), TransactionType::Deposit);
    assert_eq!(transaction.amount_int(), 100);
    assert_eq!(default.balance_int().await.unwrap(), 100);
    let new_wallet = user.create_wallet(name("New Wallet")).await.unwrap();
    let transfer = default
        .transfer(WalletTarget::Wallet(&new_wallet), 100, None)
        .await
        .unwrap();
    assert_eq!(default.balance_int().await.unwrap(), 0);
    assert_eq!(new_wallet.balance_int().await.unwrap(), 100);
    assert_eq!(
        transfer
            .withdraw()
            .await
            .unwrap()
            .expect("source dereferences actual related transaction")
            .transaction_type(),
        TransactionType::Withdraw
    );
    assert_eq!(
        transfer
            .withdraw()
            .await
            .unwrap()
            .expect("source dereferences actual related transaction")
            .amount_int(),
        -100
    );
    assert_eq!(
        transfer
            .deposit()
            .await
            .unwrap()
            .expect("source dereferences actual related transaction")
            .transaction_type(),
        TransactionType::Deposit
    );
    assert_eq!(
        transfer
            .deposit()
            .await
            .unwrap()
            .expect("source dereferences actual related transaction")
            .amount_int(),
        100
    );
    fixtures.finish().unwrap();
}

#[laravel::test(app=crate::support::create_app)]
async fn test_pay(_app: laravel::Application) {
    use super::commerce_support as commerce;
    use jwallet::product::Product;
    let fixtures = crate::support::fixture_inputs::begin_case(
        "Bavix\\Wallet\\Test\\Units\\Domain\\MultiWalletTest::test_pay",
    )
    .await
    .unwrap();
    let user = fixtures.user_multi().await.unwrap();
    let a = user
        .create_wallet(vec![("name".into(), AttributeValue::Text("a".into()))])
        .await
        .unwrap();
    let b = user
        .create_wallet(vec![("name".into(), AttributeValue::Text("b".into()))])
        .await
        .unwrap();
    let product = fixtures.item(Some(1), None).await.unwrap();
    assert_eq!(a.balance_int().await.unwrap(), 0);
    assert_eq!(b.balance_int().await.unwrap(), 0);
    a.deposit(product.amount_product(&*a).await.unwrap(), None, true)
        .await
        .unwrap();
    assert_eq!(
        jwallet::MinorAmount::Integer(a.balance_int().await.unwrap()),
        product.amount_product(&*a).await.unwrap()
    );
    b.deposit(product.amount_product(&*b).await.unwrap(), None, true)
        .await
        .unwrap();
    assert_eq!(
        jwallet::MinorAmount::Integer(b.balance_int().await.unwrap()),
        product.amount_product(&*b).await.unwrap()
    );
    let transfer = commerce::pay(&*a, &product, false).await.unwrap();
    let paid_transfer = laravel::resolve::<jwallet::purchase::PurchaseQueryHandler>()
        .await
        .unwrap()
        .one(jwallet::purchase::PurchaseQuery::create(
            &*a, &product, false, None,
        ))
        .await
        .unwrap();
    require_transfer(paid_transfer.as_ref().expect("source assertNotNull"));
    assert!(paid_transfer.is_some());
    assert_eq!(
        transfer.key(),
        paid_transfer
            .as_ref()
            .expect("source transfer receiver")
            .key()
    );
    assert!(
        paid_transfer
            .as_ref()
            .expect("source transfer receiver")
            .withdraw()
            .await
            .unwrap()
            .expect("source withdraw relation")
            .payable()
            .await
            .unwrap()
            .expect("source payable relation")
            .as_ref()
            .as_any()
            .is::<UserMulti>()
    );
    assert_eq!(
        Some(jwallet::state::WalletKey::Integer(user.key())),
        paid_transfer
            .as_ref()
            .expect("source transfer receiver")
            .withdraw()
            .await
            .unwrap()
            .expect("source withdraw relation")
            .payable()
            .await
            .unwrap()
            .expect("source payable relation")
            .holder_ref()
            .key
    );
    assert_eq!(
        transfer
            .from_wallet()
            .await
            .unwrap()
            .expect("source from relation")
            .key(),
        a.key()
    );
    assert_eq!(
        transfer
            .to_wallet()
            .await
            .unwrap()
            .expect("source to relation")
            .key(),
        commerce::wallet(&product).await.unwrap().key()
    );
    assert_eq!(transfer.status(), TransferStatus::Paid);
    assert_eq!(a.balance_int().await.unwrap(), 0);
    assert_eq!(
        jwallet::MinorAmount::Integer(commerce::balance_int(&product).await.unwrap()),
        product.amount_product(&*a).await.unwrap()
    );
    let transfer = commerce::pay(&*b, &product, false).await.unwrap();
    let paid_transfer = laravel::resolve::<jwallet::purchase::PurchaseQueryHandler>()
        .await
        .unwrap()
        .one(jwallet::purchase::PurchaseQuery::create(
            &*b, &product, false, None,
        ))
        .await
        .unwrap();
    require_transfer(paid_transfer.as_ref().expect("source assertNotNull"));
    assert!(paid_transfer.is_some());
    assert_eq!(
        transfer.key(),
        paid_transfer
            .as_ref()
            .expect("source transfer receiver")
            .key()
    );
    assert!(
        paid_transfer
            .as_ref()
            .expect("source transfer receiver")
            .withdraw()
            .await
            .unwrap()
            .expect("source withdraw relation")
            .payable()
            .await
            .unwrap()
            .expect("source payable relation")
            .as_ref()
            .as_any()
            .is::<UserMulti>()
    );
    assert_eq!(
        Some(jwallet::state::WalletKey::Integer(user.key())),
        paid_transfer
            .as_ref()
            .expect("source transfer receiver")
            .withdraw()
            .await
            .unwrap()
            .expect("source withdraw relation")
            .payable()
            .await
            .unwrap()
            .expect("source payable relation")
            .holder_ref()
            .key
    );
    assert_eq!(
        transfer
            .from_wallet()
            .await
            .unwrap()
            .expect("source from relation")
            .key(),
        b.key()
    );
    assert_eq!(
        transfer
            .to_wallet()
            .await
            .unwrap()
            .expect("source to relation")
            .key(),
        commerce::wallet(&product).await.unwrap().key()
    );
    assert_eq!(transfer.status(), TransferStatus::Paid);
    assert_eq!(b.balance_int().await.unwrap(), 0);
    assert_eq!(
        commerce::balance_int(&product).await.unwrap(),
        commerce::native_item_amount(product.amount_product(&*b).await.unwrap()) * 2
    );
    assert!(commerce::refund(&*a, &product, false, false).await.unwrap());
    assert_eq!(
        jwallet::MinorAmount::Integer(commerce::balance_int(&product).await.unwrap()),
        product.amount_product(&*a).await.unwrap()
    );
    assert_eq!(
        jwallet::MinorAmount::Integer(a.balance_int().await.unwrap()),
        product.amount_product(&*a).await.unwrap()
    );
    assert!(commerce::refund(&*b, &product, false, false).await.unwrap());
    assert_eq!(commerce::balance_int(&product).await.unwrap(), 0);
    assert_eq!(
        jwallet::MinorAmount::Integer(b.balance_int().await.unwrap()),
        product.amount_product(&*b).await.unwrap()
    );
    fixtures.finish().unwrap();
}

#[laravel::test(app=crate::support::create_app)]
async fn test_pay_item_multi_price(_app: laravel::Application) {
    use super::commerce_support as commerce;
    use jwallet::product::Product;
    let fixtures = crate::support::fixture_inputs::begin_case(
        "Bavix\\Wallet\\Test\\Units\\Domain\\MultiWalletTest::test_pay_item_multi_price",
    )
    .await
    .unwrap();
    let user = fixtures.user_multi().await.unwrap();
    let usd = user
        .create_wallet(vec![
            ("name".into(), AttributeValue::Text("Dollar USA".into())),
            (
                "meta".into(),
                AttributeValue::Json(serde_json::json!({"currency":"USD"})),
            ),
        ])
        .await
        .unwrap();
    let product = fixtures.item_multi_price(Some(1), None).await.unwrap();
    assert_eq!(usd.balance_int().await.unwrap(), 0);
    usd.deposit(product.amount_product(&*usd).await.unwrap(), None, true)
        .await
        .unwrap();
    assert_eq!(
        jwallet::MinorAmount::Integer(usd.balance_int().await.unwrap()),
        product.amount_product(&*usd).await.unwrap()
    );
    let transfer = commerce::pay(&*usd, &product, false).await.unwrap();
    let paid_transfer = laravel::resolve::<jwallet::purchase::PurchaseQueryHandler>()
        .await
        .unwrap()
        .one(jwallet::purchase::PurchaseQuery::create(
            &*usd, &product, false, None,
        ))
        .await
        .unwrap();
    require_transfer(paid_transfer.as_ref().expect("source assertNotNull"));
    assert!(paid_transfer.is_some());
    assert_eq!(
        transfer.key(),
        paid_transfer
            .as_ref()
            .expect("source transfer receiver")
            .key()
    );
    assert!(
        paid_transfer
            .as_ref()
            .expect("source transfer receiver")
            .withdraw()
            .await
            .unwrap()
            .expect("source withdraw relation")
            .payable()
            .await
            .unwrap()
            .expect("source payable relation")
            .as_ref()
            .as_any()
            .is::<UserMulti>()
    );
    assert_eq!(
        Some(jwallet::state::WalletKey::Integer(user.key())),
        paid_transfer
            .as_ref()
            .expect("source transfer receiver")
            .withdraw()
            .await
            .unwrap()
            .expect("source withdraw relation")
            .payable()
            .await
            .unwrap()
            .expect("source payable relation")
            .holder_ref()
            .key
    );
    assert_eq!(
        transfer
            .from_wallet()
            .await
            .unwrap()
            .expect("source from relation")
            .key(),
        usd.key()
    );
    assert_eq!(
        transfer
            .to_wallet()
            .await
            .unwrap()
            .expect("source to relation")
            .key(),
        commerce::wallet(&product).await.unwrap().key()
    );
    assert_eq!(transfer.status(), TransferStatus::Paid);
    assert_eq!(usd.balance_int().await.unwrap(), 0);
    assert_eq!(
        jwallet::MinorAmount::Integer(commerce::balance_int(&product).await.unwrap()),
        product.amount_product(&*usd).await.unwrap()
    );
    fixtures.finish().unwrap();
}
#[laravel::test(app=crate::support::create_app)]
async fn test_pay_item_multi_price_price_not_set_exception(_app: laravel::Application) {
    use jwallet::product::Product;
    let fixtures=crate::support::fixture_inputs::begin_case("Bavix\\Wallet\\Test\\Units\\Domain\\MultiWalletTest::test_pay_item_multi_price_price_not_set_exception").await.unwrap();
    let attempted: Result<(), ScenarioError> = async {
        let user = fixtures.user_multi().await?;
        let try_wallet = user
            .create_wallet(vec![
                ("name".into(), AttributeValue::Text("Turkish lira".into())),
                (
                    "meta".into(),
                    AttributeValue::Json(serde_json::json!({"currency":"TRY"})),
                ),
            ])
            .await?;
        let product = fixtures.item_multi_price(Some(1), None).await?;
        assert_eq!(try_wallet.balance_int().await?, 0);
        product.amount_product(&*try_wallet).await?;
        Ok(())
    }
    .await;
    fixtures.finish().unwrap();
    let failure = attempted.expect_err("source PriceNotSetException expectation");
    let error = failure
        .downcast_ref::<Error>()
        .expect("source logical typed package error envelope");
    assert!(crate::support::php_message_strict_pattern(
        "Price not set for TRY currency",
        error.message()
    ));
    assert!(
        error
            .package_exception::<crate::support::items::PriceNotSetException>()
            .is_some()
    );
}
