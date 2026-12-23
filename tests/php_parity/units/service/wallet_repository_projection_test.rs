// Ported from bavix/laravel-wallet (MIT), commit 8d1b74ba3d24e98821fe4391633b7d910a91159a.
// Source: tests/Units/Service/WalletRepositoryProjectionTest.php.

use jwallet::{
    models::Wallet, records::AttributeValue, repository::WalletRepository, state::WalletKey,
};
fn integer_key(wallet: &Wallet) -> i64 {
    match wallet.key() {
        Some(WalletKey::Integer(key)) => key,
        _ => panic!("source model's integer array key"),
    }
}
fn require_raw_string(value: Option<AttributeValue>) -> String {
    match value {
        Some(AttributeValue::Text(value)) => value,
        _ => panic!("source assertIsString(raw meta)"),
    }
}

#[laravel::test(app=crate::support::create_app)]
async fn test_update_balances_projects_extra_columns_for_batch(_app: laravel::Application) {
    let fixtures = crate::support::fixture_inputs::begin_case(
        "Bavix\\Wallet\\Test\\Units\\Service\\WalletRepositoryProjectionTest::test_update_balances_projects_extra_columns_for_batch",
    )
    .await
    .unwrap();
    let first = fixtures.buyer().await.unwrap();
    let second = fixtures.buyer().await.unwrap();
    let first_wallet = first.wallet().await.unwrap();
    let second_wallet = second.wallet().await.unwrap();
    first_wallet
        .force_fill(vec![("meta".into(), AttributeValue::Null)])
        .unwrap();
    first_wallet.save_quietly().await.unwrap();
    second_wallet
        .force_fill(vec![("meta".into(), AttributeValue::Null)])
        .unwrap();
    second_wallet.save_quietly().await.unwrap();
    let wallet_repository = laravel::resolve::<WalletRepository>().await.unwrap();
    wallet_repository
        .update_balances(
            vec![
                (integer_key(&first_wallet), "111".into()),
                (integer_key(&second_wallet), "222".into()),
            ],
            vec![
                (
                    999_999,
                    vec![(
                        "name".into(),
                        AttributeValue::Text("must-be-skipped".into()),
                    )],
                ),
                (
                    integer_key(&first_wallet),
                    vec![(
                        "meta".into(),
                        AttributeValue::Text("{\"projection\":true}".into()),
                    )],
                ),
            ],
        )
        .await
        .unwrap();
    first_wallet.refresh().await.unwrap();
    second_wallet.refresh().await.unwrap();
    assert_eq!(first_wallet.balance_int().await.unwrap(), 111);
    assert_eq!(second_wallet.balance_int().await.unwrap(), 222);
    let meta = require_raw_string(first_wallet.raw_original("meta"));
    // JsonMatches canonicalizes JSON objects; this expected object contains one boolean value.
    let actual = serde_json::from_str::<serde_json::Value>(&meta)
        .expect("source JSON assertion requires valid JSON");
    assert_eq!(actual, serde_json::json!({"projection":true}));
    assert!(matches!(
        second_wallet.raw_original("meta"),
        None | Some(AttributeValue::Null)
    ));
    fixtures.finish().unwrap();
}
