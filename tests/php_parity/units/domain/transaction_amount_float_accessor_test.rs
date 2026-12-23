// Ported from bavix/laravel-wallet (MIT), commit 8d1b74ba3d24e98821fe4391633b7d910a91159a.
// Source: tests/Units/Domain/TransactionAmountFloatAccessorTest.php.

use jwallet::records::AttributeValue;
fn require_transaction(_: &std::sync::Arc<jwallet::models::Transaction>) {}

#[laravel::test(app=crate::support::create_app)]
async fn test_transaction_amount_float_accessor(_app: laravel::Application) {
    let fixtures = crate::support::fixture_inputs::begin_case(
        "Bavix\\Wallet\\Test\\Units\\Domain\\TransactionAmountFloatAccessorTest::test_transaction_amount_float_accessor",
    )
    .await
    .unwrap();
    let user = fixtures.user_multi().await.unwrap();
    let two_decimal_wallet = user
        .create_wallet(vec![
            (
                "name".into(),
                AttributeValue::Text("2 Floating point".into()),
            ),
            (
                "slug".into(),
                AttributeValue::Text("2-floating-point".into()),
            ),
            ("decimal_places".into(), AttributeValue::Integer(2)),
        ])
        .await
        .unwrap();
    let amount_two_decimal = 1.11;
    let two_decimal_transaction = two_decimal_wallet
        .deposit_float(amount_two_decimal, None, true)
        .await
        .unwrap();
    require_transaction(&two_decimal_transaction);
    // Independent literal is the source PHP string cast of the explicit 1.11 input.
    assert_eq!(
        two_decimal_transaction.amount_float().await.unwrap(),
        "1.11",
        "amount float is same decimal places"
    );
    let four_decimal_wallet = user
        .create_wallet(vec![
            (
                "name".into(),
                AttributeValue::Text("4 Floating point".into()),
            ),
            (
                "slug".into(),
                AttributeValue::Text("4-floating-point".into()),
            ),
            ("decimal_places".into(), AttributeValue::Integer(4)),
        ])
        .await
        .unwrap();
    let amount_four_decimal = 1.1111;
    let four_decimal_transaction = four_decimal_wallet
        .deposit_float(amount_four_decimal, None, true)
        .await
        .unwrap();
    require_transaction(&four_decimal_transaction);
    assert_eq!(
        four_decimal_transaction.amount_float().await.unwrap(),
        "1.1111",
        "amount float is same decimal places"
    );
    fixtures.finish().unwrap();
}
