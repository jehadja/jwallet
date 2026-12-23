// Ported from bavix/laravel-wallet (MIT), commit 8d1b74ba3d24e98821fe4391633b7d910a91159a.
// Source: tests/Units/Domain/TaxTest.php.
use super::commerce_support::*;
use crate::support::{
    fixture_inputs::begin_case, php_int, php_message_strict_pattern, php_number_int,
};
use jwallet::{
    MinorAmount,
    models::WalletTarget,
    product::{Product, Taxable},
};
#[laravel::test(app=crate::support::create_app)]
async fn test_pay(_app: laravel::Application) {
    let fixtures = begin_case("Bavix\\Wallet\\Test\\Units\\Domain\\TaxTest::test_pay")
        .await
        .unwrap();
    let buyer = fixtures.buyer().await.unwrap();
    let product = fixtures.item_tax(Some(1), None).await.unwrap();
    let math = jwallet::math::Math::from(
        laravel::resolve::<dyn jwallet::math::MathOperations>()
            .await
            .unwrap(),
    );
    let fee = php_int(
        &math
            .div(
                math.mul(
                    product.amount_product(&buyer).await.unwrap(),
                    scalar_number(product.fee_percent().await.unwrap()),
                    None,
                )
                .unwrap(),
                100,
                None,
            )
            .unwrap(),
    );
    let expected_balance = php_int(
        &math
            .add(product.amount_product(&buyer).await.unwrap(), fee, None)
            .unwrap(),
    );
    assert_eq!(buyer.balance_int().await.unwrap(), 0);
    buyer.deposit(expected_balance).await.unwrap();
    assert_ne!(buyer.balance_int().await.unwrap(), 0);
    let transfer = pay(&buyer, &product, false).await.unwrap();
    require_transfer(&transfer);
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
    assert_eq!(withdraw.amount_int(), -expected_balance);
    assert_eq!(
        MinorAmount::Integer(deposit.amount_int()),
        product.amount_product(&buyer).await.unwrap()
    );
    assert_ne!(deposit.amount_int(), withdraw.amount_int());
    assert_eq!(php_number_int(transfer.fee()), fee);
    refund(&buyer, &product, false, false).await.unwrap();
    assert_eq!(buyer.balance_int().await.unwrap(), deposit.amount_int());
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
    let fixtures = begin_case("Bavix\\Wallet\\Test\\Units\\Domain\\TaxTest::test_gift")
        .await
        .unwrap();
    let santa = fixtures.buyer().await.unwrap();
    let child = fixtures.buyer().await.unwrap();
    let product = fixtures.item_tax(Some(1), None).await.unwrap();
    let math = jwallet::math::Math::from(
        laravel::resolve::<dyn jwallet::math::MathOperations>()
            .await
            .unwrap(),
    );
    let fee = php_int(
        &math
            .div(
                math.mul(
                    product.amount_product(&santa).await.unwrap(),
                    scalar_number(product.fee_percent().await.unwrap()),
                    None,
                )
                .unwrap(),
                100,
                None,
            )
            .unwrap(),
    );
    let expected_balance = php_int(
        &math
            .add(product.amount_product(&santa).await.unwrap(), fee, None)
            .unwrap(),
    );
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
    require_transfer(&transfer);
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
    assert_eq!(withdraw.amount_int(), -expected_balance);
    assert_eq!(
        MinorAmount::Integer(deposit.amount_int()),
        product.amount_product(&santa).await.unwrap()
    );
    assert_ne!(deposit.amount_int(), withdraw.amount_int());
    assert_eq!(fee, php_number_int(transfer.fee()));
    assert!(!safe_refund_gift(&santa, &product, false).await.unwrap());
    assert!(refund_gift(&child, &product, false).await.unwrap());
    assert_eq!(santa.balance_int().await.unwrap(), deposit.amount_int());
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
    let fixtures = begin_case("Bavix\\Wallet\\Test\\Units\\Domain\\TaxTest::test_gift_fail")
        .await
        .unwrap();
    let attempted: Result<(), ScenarioError> = async {
        let santa = fixtures.buyer().await?;
        let child = fixtures.buyer().await?;
        let product = fixtures.item_tax(Some(1), Some(200)).await?;
        assert_eq!(santa.balance_int().await?, 0);
        assert_eq!(child.balance_int().await?, 0);
        santa.deposit(product.amount_product(&santa).await?).await?;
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
