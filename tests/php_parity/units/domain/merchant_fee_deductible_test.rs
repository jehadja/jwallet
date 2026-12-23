// Ported from bavix/laravel-wallet (MIT), commit 8d1b74ba3d24e98821fe4391633b7d910a91159a.
// Source: tests/Units/Domain/MerchantFeeDeductibleTest.php.
use super::commerce_support::*;
use crate::support::{
    fixture_inputs::begin_case, php_int, php_message_strict_pattern, php_number_int,
};
use jwallet::{
    models::WalletTarget,
    product::{Product, Taxable},
    records::AttributeValue,
    transfer::TransferStatus,
};

#[laravel::test(app=crate::support::create_app)]
async fn test_pay(_app: laravel::Application) {
    let fixtures =
        begin_case("Bavix\\Wallet\\Test\\Units\\Domain\\MerchantFeeDeductibleTest::test_pay")
            .await
            .unwrap();
    let buyer = fixtures.buyer().await.unwrap();
    let product = fixtures
        .item_merchant_fee_deductible(Some(1), Some(100))
        .await
        .unwrap();
    let math = jwallet::math::Math::from(
        laravel::resolve::<dyn jwallet::math::MathOperations>()
            .await
            .unwrap(),
    );
    let product_price = native_item_amount(product.amount_product(&buyer).await.unwrap());
    let fee = php_int(
        &math
            .div(
                math.mul(
                    product_price,
                    scalar_number(product.fee_percent().await.unwrap()),
                    None,
                )
                .unwrap(),
                100,
                None,
            )
            .unwrap(),
    );
    let expected_balance = product_price;
    assert_eq!(buyer.balance_int().await.unwrap(), 0);
    buyer.deposit(expected_balance).await.unwrap();
    assert_ne!(buyer.balance_int().await.unwrap(), 0);
    let transfer = pay(&buyer, &product, false).await.unwrap();
    let withdraw = transfer
        .withdraw()
        .await
        .unwrap()
        .expect("source withdraw relation");
    let deposit = transfer
        .deposit()
        .await
        .unwrap()
        .expect("source deposit relation");
    assert_eq!(withdraw.amount_int(), -product_price);
    let expected_merchant_amount = product_price - fee;
    assert_eq!(
        balance_int(&product).await.unwrap(),
        expected_merchant_amount
    );
    assert_ne!(deposit.amount_int(), withdraw.amount_int());
    assert_eq!(php_number_int(transfer.fee()), fee);
    refund(&buyer, &product, false, false).await.unwrap();
    assert_eq!(
        buyer.balance_int().await.unwrap(),
        php_int(&deposit.amount())
    );
    assert_eq!(balance_int(&product).await.unwrap(), 0);
    buyer
        .withdraw(buyer.balance().await.unwrap())
        .await
        .unwrap();
    assert_eq!(buyer.balance_int().await.unwrap(), 0);
    fixtures.finish().unwrap();
}

#[laravel::test(app=crate::support::create_app)]
async fn test_gift(_app: laravel::Application) {
    let fixtures =
        begin_case("Bavix\\Wallet\\Test\\Units\\Domain\\MerchantFeeDeductibleTest::test_gift")
            .await
            .unwrap();
    let santa = fixtures.buyer().await.unwrap();
    let child = fixtures.buyer().await.unwrap();
    let product = fixtures
        .item_merchant_fee_deductible(Some(1), Some(100))
        .await
        .unwrap();
    let math = jwallet::math::Math::from(
        laravel::resolve::<dyn jwallet::math::MathOperations>()
            .await
            .unwrap(),
    );
    let product_price = native_item_amount(product.amount_product(&santa).await.unwrap());
    let fee = php_int(
        &math
            .div(
                math.mul(
                    product_price,
                    scalar_number(product.fee_percent().await.unwrap()),
                    None,
                )
                .unwrap(),
                100,
                None,
            )
            .unwrap(),
    );
    let expected_balance = product_price;
    assert_eq!(santa.balance_int().await.unwrap(), 0);
    assert_eq!(child.balance_int().await.unwrap(), 0);
    santa.deposit(expected_balance).await.unwrap();
    assert_ne!(santa.balance_int().await.unwrap(), 0);
    assert_eq!(child.balance_int().await.unwrap(), 0);
    let transfer = santa
        .wallet()
        .await
        .unwrap()
        .gift(WalletTarget::Holder(&child), &product, false)
        .await
        .unwrap();
    let withdraw = transfer
        .withdraw()
        .await
        .unwrap()
        .expect("source withdraw relation");
    let deposit = transfer
        .deposit()
        .await
        .unwrap()
        .expect("source deposit relation");
    assert_eq!(withdraw.amount_int(), -product_price);
    let expected_merchant_amount = product_price - fee;
    assert_eq!(
        balance_int(&product).await.unwrap(),
        expected_merchant_amount
    );
    assert_ne!(deposit.amount_int(), withdraw.amount_int());
    assert_eq!(fee, php_number_int(transfer.fee()));
    assert!(!safe_refund_gift(&santa, &product, false).await.unwrap());
    assert!(refund_gift(&child, &product, false).await.unwrap());
    assert_eq!(
        santa.balance_int().await.unwrap(),
        php_int(&deposit.amount())
    );
    assert_eq!(child.balance_int().await.unwrap(), 0);
    assert_eq!(balance_int(&product).await.unwrap(), 0);
    santa
        .withdraw(santa.balance().await.unwrap())
        .await
        .unwrap();
    assert_eq!(santa.balance_int().await.unwrap(), 0);
    fixtures.finish().unwrap();
}

#[laravel::test(app=crate::support::create_app)]
async fn test_gift_fail(_app: laravel::Application) {
    let fixtures =
        begin_case("Bavix\\Wallet\\Test\\Units\\Domain\\MerchantFeeDeductibleTest::test_gift_fail")
            .await
            .unwrap();
    let attempted: Result<(), ScenarioError> = async {
        let santa = fixtures.buyer().await?;
        let child = fixtures.buyer().await?;
        let product = fixtures
            .item_merchant_fee_deductible(Some(1), Some(200))
            .await?;
        assert_eq!(santa.balance_int().await?, 0);
        assert_eq!(child.balance_int().await?, 0);
        let product_price = native_item_amount(product.amount_product(&santa).await?);
        santa.deposit(product_price - 1).await?;
        assert_ne!(santa.balance_int().await?, 0);
        assert_eq!(child.balance_int().await?, 0);
        santa
            .wallet()
            .await?
            .gift(WalletTarget::Holder(&child), &product, false)
            .await?;
        assert_eq!(santa.balance_int().await?, 0);
        Ok(())
    }
    .await;
    fixtures.finish().unwrap();
    let failure = attempted.expect_err("source InsufficientFunds expectation");
    let error = failure
        .downcast_ref::<jwallet::Error>()
        .expect("source logical package identity");
    assert_eq!(error.kind(), jwallet::ErrorKind::InsufficientFunds);
    assert_eq!(error.code(), "16");
    assert!(php_message_strict_pattern(
        "Insufficient funds",
        error.message()
    ));
}

#[laravel::test(app=crate::support::create_app)]
async fn test_pay_with_exact_amount(_app: laravel::Application) {
    let fixtures = begin_case(
        "Bavix\\Wallet\\Test\\Units\\Domain\\MerchantFeeDeductibleTest::test_pay_with_exact_amount",
    )
    .await
    .unwrap();
    let buyer = fixtures.buyer().await.unwrap();
    let product = fixtures
        .item_merchant_fee_deductible(Some(1), Some(100))
        .await
        .unwrap();
    let product_price = native_item_amount(product.amount_product(&buyer).await.unwrap());
    let math = jwallet::math::Math::from(
        laravel::resolve::<dyn jwallet::math::MathOperations>()
            .await
            .unwrap(),
    );
    let fee = php_int(
        &math
            .div(
                math.mul(
                    product_price,
                    scalar_number(product.fee_percent().await.unwrap()),
                    None,
                )
                .unwrap(),
                100,
                None,
            )
            .unwrap(),
    );
    buyer.deposit(product_price).await.unwrap();
    assert_eq!(buyer.balance_int().await.unwrap(), product_price);
    pay(&buyer, &product, false).await.unwrap();
    assert_eq!(buyer.balance_int().await.unwrap(), 0);
    let expected_merchant_amount = product_price - fee;
    assert_eq!(
        balance_int(&product).await.unwrap(),
        expected_merchant_amount
    );
    fixtures.finish().unwrap();
}

#[laravel::test(app=crate::support::create_app)]
async fn test_pay_multi_wallet(_app: laravel::Application) {
    let fixtures = begin_case(
        "Bavix\\Wallet\\Test\\Units\\Domain\\MerchantFeeDeductibleTest::test_pay_multi_wallet",
    )
    .await
    .unwrap();
    let user = fixtures.user_multi().await.unwrap();
    let wallet1 = user
        .create_wallet(vec![(
            "name".into(),
            AttributeValue::Text("wallet1".into()),
        )])
        .await
        .unwrap();
    let wallet2 = user
        .create_wallet(vec![(
            "name".into(),
            AttributeValue::Text("wallet2".into()),
        )])
        .await
        .unwrap();
    let product = fixtures
        .item_merchant_fee_deductible(Some(1), Some(100))
        .await
        .unwrap();
    let math = jwallet::math::Math::from(
        laravel::resolve::<dyn jwallet::math::MathOperations>()
            .await
            .unwrap(),
    );
    let product_price1 =
        native_item_amount(product.amount_product(wallet1.as_ref()).await.unwrap());
    let product_price2 =
        native_item_amount(product.amount_product(wallet2.as_ref()).await.unwrap());
    let fee1 = php_int(
        &math
            .div(
                math.mul(
                    product_price1,
                    scalar_number(product.fee_percent().await.unwrap()),
                    None,
                )
                .unwrap(),
                100,
                None,
            )
            .unwrap(),
    );
    let fee2 = php_int(
        &math
            .div(
                math.mul(
                    product_price2,
                    scalar_number(product.fee_percent().await.unwrap()),
                    None,
                )
                .unwrap(),
                100,
                None,
            )
            .unwrap(),
    );
    wallet1.deposit(product_price1, None, true).await.unwrap();
    wallet2.deposit(product_price2, None, true).await.unwrap();
    assert_eq!(wallet1.balance_int().await.unwrap(), product_price1);
    assert_eq!(wallet2.balance_int().await.unwrap(), product_price2);
    let transfer1 = pay(wallet1.as_ref(), &product, false).await.unwrap();
    assert_eq!(transfer1.status(), TransferStatus::Paid);
    assert_eq!(wallet1.balance_int().await.unwrap(), 0);
    let expected_merchant_amount1 = product_price1 - fee1;
    assert_eq!(
        balance_int(&product).await.unwrap(),
        expected_merchant_amount1
    );
    let transfer2 = pay(wallet2.as_ref(), &product, false).await.unwrap();
    assert_eq!(transfer2.status(), TransferStatus::Paid);
    assert_eq!(wallet2.balance_int().await.unwrap(), 0);
    let expected_merchant_amount2 = product_price2 - fee2;
    assert_eq!(
        balance_int(&product).await.unwrap(),
        expected_merchant_amount1 + expected_merchant_amount2
    );
    assert!(
        refund(wallet1.as_ref(), &product, false, false)
            .await
            .unwrap()
    );
    assert_eq!(
        wallet1.balance_int().await.unwrap(),
        expected_merchant_amount1
    );
    assert_eq!(
        balance_int(&product).await.unwrap(),
        expected_merchant_amount2
    );
    assert!(
        refund(wallet2.as_ref(), &product, false, false)
            .await
            .unwrap()
    );
    assert_eq!(
        wallet2.balance_int().await.unwrap(),
        expected_merchant_amount2
    );
    assert_eq!(balance_int(&product).await.unwrap(), 0);
    fixtures.finish().unwrap();
}

#[laravel::test(app=crate::support::create_app)]
async fn test_transfer(_app: laravel::Application) {
    let fixtures =
        begin_case("Bavix\\Wallet\\Test\\Units\\Domain\\MerchantFeeDeductibleTest::test_transfer")
            .await
            .unwrap();
    let from = fixtures.buyer().await.unwrap();
    let to = fixtures.buyer().await.unwrap();
    let math = jwallet::math::Math::from(
        laravel::resolve::<dyn jwallet::math::MathOperations>()
            .await
            .unwrap(),
    );
    let amount = 100_i64;
    let fee_percent = 5.0_f64;
    let fee = php_int(
        &math
            .div(
                math.mul(amount, jwallet::NumberInput::LegacyFloat(fee_percent), None)
                    .unwrap(),
                100,
                None,
            )
            .unwrap(),
    );
    let product = fixtures
        .item_merchant_fee_deductible(Some(1), Some(0))
        .await
        .unwrap();
    from.deposit(amount).await.unwrap();
    assert_eq!(from.balance_int().await.unwrap(), amount);
    assert_eq!(to.balance_int().await.unwrap(), 0);
    assert_eq!(balance_int(&product).await.unwrap(), 0);
    let result = transfer(
        WalletTarget::Holder(&from),
        WalletTarget::Holder(&product),
        amount,
        None,
    )
    .await
    .unwrap();
    assert_eq!(result.status(), TransferStatus::Transfer);
    assert_eq!(from.balance_int().await.unwrap(), 0);
    let expected_merchant_amount = amount - fee;
    assert_eq!(
        balance_int(&product).await.unwrap(),
        expected_merchant_amount
    );
    assert_eq!(php_number_int(result.fee()), fee);
    transfer(
        WalletTarget::Holder(&product),
        WalletTarget::Holder(&from),
        balance_int(&product).await.unwrap(),
        None,
    )
    .await
    .unwrap();
    assert_eq!(from.balance_int().await.unwrap(), expected_merchant_amount);
    assert_eq!(balance_int(&product).await.unwrap(), 0);
    fixtures.finish().unwrap();
}
