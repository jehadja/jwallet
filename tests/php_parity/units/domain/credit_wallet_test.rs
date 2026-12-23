// Ported from bavix/laravel-wallet (MIT), commit 8d1b74ba3d24e98821fe4391633b7d910a91159a.
// Source: tests/Units/Domain/CreditWalletTest.php.
use crate::support::php_float;
use jwallet::records::AttributeValue;
use std::sync::Arc;
fn require_transaction(_: &Arc<jwallet::models::Transaction>) {}

#[laravel::test(app=crate::support::create_app)]
async fn test_credit_limit(_app: laravel::Application) {
    let fixtures = crate::support::fixture_inputs::begin_case(
        "Bavix\\Wallet\\Test\\Units\\Domain\\CreditWalletTest::test_credit_limit",
    )
    .await
    .unwrap();
    let user = fixtures.user_multi().await.unwrap();
    let wallet = user
        .create_wallet(vec![
            ("name".into(), AttributeValue::Text("Credit USD".into())),
            ("slug".into(), AttributeValue::Text("credit-usd".into())),
            (
                "meta".into(),
                AttributeValue::Json(serde_json::json!({"credit":10000,"currency":"USD"})),
            ),
        ])
        .await
        .unwrap();
    let transaction = wallet.deposit(1000, None, true).await.unwrap();
    require_transaction(&transaction);
    assert_eq!(wallet.balance_int().await.unwrap(), 1000);
    assert_eq!(php_float(&wallet.balance_float().await.unwrap()), 10.0);
    let transaction = wallet.withdraw(10000, None, true).await.unwrap();
    require_transaction(&transaction);
    assert_eq!(wallet.balance_int().await.unwrap(), -9000);
    fixtures.finish().unwrap();
}

#[laravel::test(app=crate::support::create_app)]
async fn test_credit_limit_balance_zero(_app: laravel::Application) {
    let fixtures = crate::support::fixture_inputs::begin_case(
        "Bavix\\Wallet\\Test\\Units\\Domain\\CreditWalletTest::test_credit_limit_balance_zero",
    )
    .await
    .unwrap();
    let user = fixtures.user_multi().await.unwrap();
    let wallet = user
        .create_wallet(vec![
            ("name".into(), AttributeValue::Text("Credit USD".into())),
            ("slug".into(), AttributeValue::Text("credit-usd".into())),
            (
                "meta".into(),
                AttributeValue::Json(serde_json::json!({"credit":10000,"currency":"USD"})),
            ),
        ])
        .await
        .unwrap();
    assert_eq!(wallet.balance_int().await.unwrap(), 0);
    assert_eq!(php_float(&wallet.balance_float().await.unwrap()), 0.0);
    let transaction = wallet.withdraw(10000, None, true).await.unwrap();
    require_transaction(&transaction);
    assert_eq!(wallet.balance_int().await.unwrap(), -10000);
    fixtures.finish().unwrap();
}

#[laravel::test(app=crate::support::create_app)]
async fn test_frozen_balance(_app: laravel::Application) {
    let fixtures = crate::support::fixture_inputs::begin_case(
        "Bavix\\Wallet\\Test\\Units\\Domain\\CreditWalletTest::test_frozen_balance",
    )
    .await
    .unwrap();
    let user = fixtures.buyer().await.unwrap();
    assert!(!user.relation_loaded("wallet").await.unwrap());
    assert_eq!(user.wallet().await.unwrap().balance_int().await.unwrap(), 0);
    laravel::resolve::<jwallet::atomic::AtomicService>()
        .await
        .unwrap()
        .block(jwallet::models::WalletTarget::Holder(&user), async || {
            user.deposit(1000).await?;
            let meta =
                crate::support::php_array_subtract(user.wallet().await?.meta(), "credit", 1000);
            user.wallet().await?.set_meta(Some(meta))?;
            user.wallet().await?.save_or_fail().await?;
            Ok(())
        })
        .await
        .unwrap();
    assert_eq!(
        user.wallet().await.unwrap().balance_int().await.unwrap(),
        1000
    );
    assert_eq!(php_float(&user.wallet().await.unwrap().credit()), -1000.0);
    assert!(!user.can_withdraw(1, false).await.unwrap());
    fixtures.finish().unwrap();
}
