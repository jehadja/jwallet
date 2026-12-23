// Ported from bavix/laravel-wallet (MIT), commit 8d1b74ba3d24e98821fe4391633b7d910a91159a.
// Source: tests/Units/Domain/WalletExtensionTest.php.
use crate::support::{models::TestTransaction, php_wallet_key_int};
use jwallet::records::AttributeValue;
use serde_json::json;

#[laravel::test(app=crate::support::extensions::create_extension_app)]
async fn test_custom_attribute(_app: laravel::Application) {
    let fixtures = crate::support::fixture_inputs::begin_case(
        "Bavix\\Wallet\\Test\\Units\\Domain\\WalletExtensionTest::test_custom_attribute",
    )
    .await
    .unwrap();
    let buyer = fixtures.buyer().await.unwrap();
    assert!(!buyer.relation_loaded("wallet").await.unwrap());
    let transaction = buyer
        .deposit_with_options(1000, Some(json!({"bank_method":"VietComBank"})), true)
        .await
        .unwrap();
    assert!(php_wallet_key_int(transaction.key()) > 0);
    assert_eq!(transaction.amount_int(), buyer.balance_int().await.unwrap());
    let actual = transaction
        .record::<TestTransaction>()
        .expect("source actual configured Transaction subtype");
    assert!(
        matches!(actual.raw_bank_method(),Some(AttributeValue::Text(value)) if value=="VietComBank")
    );
    fixtures.finish().unwrap();
}

#[laravel::test(app=crate::support::extensions::create_money_app)]
async fn test_transaction_money_attribute(_app: laravel::Application) {
    let fixtures = crate::support::fixture_inputs::begin_case(
        "Bavix\\Wallet\\Test\\Units\\Domain\\WalletExtensionTest::test_transaction_money_attribute",
    )
    .await
    .unwrap();
    let buyer = fixtures.buyer().await.unwrap();
    assert!(!buyer.relation_loaded("wallet").await.unwrap());
    let transaction = buyer
        .deposit_with_options(1000, Some(json!({"currency":"EUR"})), true)
        .await
        .unwrap();
    assert!(php_wallet_key_int(transaction.key()) > 0);
    assert_eq!(transaction.amount_int(), buyer.balance_int().await.unwrap());
    let actual = transaction
        .record::<crate::support::extensions::TransactionMoneyRecord>()
        .expect("source actual TransactionMoney subtype");
    assert_eq!(actual.currency().amount, "1000");
    assert_eq!(actual.currency().currency, "EUR");
    fixtures.finish().unwrap();
}

#[laravel::test(app=crate::support::extensions::create_extension_app)]
async fn test_no_custom_attribute(_app: laravel::Application) {
    let fixtures = crate::support::fixture_inputs::begin_case(
        "Bavix\\Wallet\\Test\\Units\\Domain\\WalletExtensionTest::test_no_custom_attribute",
    )
    .await
    .unwrap();
    let buyer = fixtures.buyer().await.unwrap();
    assert!(!buyer.relation_loaded("wallet").await.unwrap());
    let transaction = buyer.deposit(1000).await.unwrap();
    assert_eq!(transaction.amount_int(), buyer.balance_int().await.unwrap());
    let actual = transaction
        .record::<TestTransaction>()
        .expect("source actual configured Transaction subtype");
    assert!(matches!(
        actual.raw_bank_method(),
        None | Some(AttributeValue::Null)
    ));
    fixtures.finish().unwrap();
}
