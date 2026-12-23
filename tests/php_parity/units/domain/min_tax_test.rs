// Ported from bavix/laravel-wallet (MIT), commit 8d1b74ba3d24e98821fe4391633b7d910a91159a.
// Source: tests/Units/Domain/MinTaxTest.php.
use super::commerce_support::*;
use crate::support::{fixture_inputs::begin_case, php_number_int};
use jwallet::{
    MinorAmount, NumberInput,
    product::{MaximalTaxable, MinimalTaxable, Product, Taxable},
};

#[laravel::test(app=crate::support::create_app)]
async fn test_pay_minimal_tax(_app: laravel::Application) {
    let fixtures =
        begin_case("Bavix\\Wallet\\Test\\Units\\Domain\\MinTaxTest::test_pay_minimal_tax")
            .await
            .unwrap();
    let buyer = fixtures.buyer().await.unwrap();
    let product = fixtures.item_min_tax(Some(1), None).await.unwrap();
    let mut fee = php_number_int(NumberInput::LegacyFloat(
        native_item_amount(product.amount_product(&buyer).await.unwrap()) as f64
            * native_fee_float(product.fee_percent().await.unwrap())
            / 100.0,
    ));
    if fee < native_discount(product.minimal_fee().await.unwrap()) {
        fee = native_discount(product.minimal_fee().await.unwrap());
    }
    let expected_balance = native_item_amount(product.amount_product(&buyer).await.unwrap()) + fee;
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
async fn test_pay_maximal_tax(_app: laravel::Application) {
    let fixtures =
        begin_case("Bavix\\Wallet\\Test\\Units\\Domain\\MinTaxTest::test_pay_maximal_tax")
            .await
            .unwrap();
    let buyer = fixtures.buyer().await.unwrap();
    let product = fixtures.item_max_tax(Some(1), Some(12000)).await.unwrap();
    let mut fee = php_number_int(NumberInput::LegacyFloat(
        native_item_amount(product.amount_product(&buyer).await.unwrap()) as f64
            * native_fee_float(product.fee_percent().await.unwrap())
            / 100.0,
    ));
    if fee > native_discount(product.maximal_fee().await.unwrap()) {
        fee = native_discount(product.maximal_fee().await.unwrap());
    }
    let expected_balance = native_item_amount(product.amount_product(&buyer).await.unwrap()) + fee;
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
