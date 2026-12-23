// Ported from bavix/laravel-wallet (MIT), commit 8d1b74ba3d24e98821fe4391633b7d910a91159a.
// Source: tests/Units/Domain/DiscountTaxTest.php.
use super::commerce_support::*;
use crate::support::{
    buyers::Buyer, fixture_inputs::begin_case, item_policies::ItemDiscountTax, php_int,
    php_message_strict_pattern, php_number_int,
};
use jwallet::{
    Error, ErrorKind,
    models::{ModelOwner, TransactionType, WalletTarget},
    pricing::{DiscountService, TaxService},
    product::{Discount, Product},
    transfer::TransferStatus,
};
fn expected_stock_error(failure: ScenarioError) {
    let error = failure
        .downcast_ref::<Error>()
        .expect("source logical ProductEnded identity");
    assert_eq!(error.kind(), ErrorKind::ProductEnded);
    assert_eq!(error.code(), "32");
    assert!(php_message_strict_pattern(
        "The product is out of stock",
        error.message()
    ));
}
#[laravel::test(app=crate::support::create_app)]
async fn test_pay(_app: laravel::Application) {
    let fixtures = begin_case("Bavix\\Wallet\\Test\\Units\\Domain\\DiscountTaxTest::test_pay")
        .await
        .unwrap();
    let buyer = fixtures.buyer().await.unwrap();
    let product = fixtures.item_discount_tax(None, None).await.unwrap();
    assert_eq!(buyer.balance_int().await.unwrap(), 0);
    let fee = php_int(
        &laravel::resolve::<TaxService>()
            .await
            .unwrap()
            .get_fee(
                WalletTarget::Holder(&product),
                product.amount_product(&buyer).await.unwrap(),
            )
            .await
            .unwrap(),
    );
    buyer
        .deposit(native_item_amount(product.amount_product(&buyer).await.unwrap()) + fee)
        .await
        .unwrap();
    assert_eq!(
        buyer.balance_int().await.unwrap(),
        native_item_amount(product.amount_product(&buyer).await.unwrap()) + fee
    );
    let transfer = pay(&buyer, &product, false).await.unwrap();
    require_transfer(&transfer);
    assert_eq!(transfer.status(), TransferStatus::Paid);
    assert_eq!(
        buyer.balance_int().await.unwrap(),
        native_discount(product.personal_discount(&buyer).await.unwrap())
    );
    assert_eq!(
        php_number_int(transfer.discount()),
        native_discount(product.personal_discount(&buyer).await.unwrap())
    );
    assert_eq!(php_number_int(transfer.fee()), fee);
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
    require_transaction(&withdraw);
    require_transaction(&deposit);
    assert!(
        withdraw
            .payable()
            .await
            .unwrap()
            .expect("source payable")
            .as_ref()
            .as_any()
            .is::<Buyer>()
    );
    assert!(
        deposit
            .payable()
            .await
            .unwrap()
            .expect("source payable")
            .as_ref()
            .as_any()
            .is::<ItemDiscountTax>()
    );
    assert_eq!(
        withdraw
            .payable()
            .await
            .unwrap()
            .expect("source payable")
            .holder_ref()
            .key,
        Some(jwallet::state::WalletKey::Integer(buyer.key()))
    );
    assert_eq!(
        deposit
            .payable()
            .await
            .unwrap()
            .expect("source payable")
            .holder_ref()
            .key,
        ModelOwner::holder_ref(&product).key
    );
    assert!(
        transfer
            .from_wallet()
            .await
            .unwrap()
            .expect("source from")
            .holder()
            .await
            .unwrap()
            .expect("source holder")
            .as_ref()
            .as_any()
            .is::<Buyer>()
    );
    require_wallet(&transfer.from_wallet().await.unwrap().expect("source from"));
    assert!(
        transfer
            .to_wallet()
            .await
            .unwrap()
            .expect("source to")
            .holder()
            .await
            .unwrap()
            .expect("source holder")
            .as_ref()
            .as_any()
            .is::<ItemDiscountTax>()
    );
    require_wallet(
        &transfer
            .to_wallet()
            .await
            .unwrap()
            .expect("source to")
            .wallet()
            .await
            .unwrap(),
    );
    assert_eq!(
        buyer.wallet().await.unwrap().key(),
        transfer
            .from_wallet()
            .await
            .unwrap()
            .expect("source from")
            .key()
    );
    assert_eq!(
        Some(jwallet::state::WalletKey::Integer(buyer.key())),
        transfer
            .from_wallet()
            .await
            .unwrap()
            .expect("source from")
            .holder()
            .await
            .unwrap()
            .expect("source holder")
            .holder_ref()
            .key
    );
    assert_eq!(
        wallet(&product).await.unwrap().key(),
        transfer
            .to_wallet()
            .await
            .unwrap()
            .expect("source to")
            .key()
    );
    assert_eq!(
        ModelOwner::holder_ref(&product).key,
        transfer
            .to_wallet()
            .await
            .unwrap()
            .expect("source to")
            .holder()
            .await
            .unwrap()
            .expect("source holder")
            .holder_ref()
            .key
    );
    fixtures.finish().unwrap();
}

#[laravel::test(app=crate::support::create_app)]
async fn test_out_of_stock(_app: laravel::Application) {
    let fixtures =
        begin_case("Bavix\\Wallet\\Test\\Units\\Domain\\DiscountTaxTest::test_out_of_stock")
            .await
            .unwrap();
    let attempted: Result<(), ScenarioError> = async {
        let buyer = fixtures.buyer().await?;
        let product = fixtures.item_discount_tax(Some(1), None).await?;
        let fee = php_int(
            &laravel::resolve::<TaxService>()
                .await
                .map_err(Error::from_framework_transport)?
                .get_fee(
                    WalletTarget::Holder(&product),
                    product.amount_product(&buyer).await?,
                )
                .await?,
        );
        buyer
            .deposit(native_item_amount(product.amount_product(&buyer).await?) + fee)
            .await?;
        pay(&buyer, &product, false).await?;
        pay(&buyer, &product, false).await?;
        Ok(())
    }
    .await;
    fixtures.finish().unwrap();
    expected_stock_error(attempted.expect_err("source ProductEnded expectation"));
}

#[laravel::test(app=crate::support::create_app)]
async fn test_force_pay(_app: laravel::Application) {
    let fixtures =
        begin_case("Bavix\\Wallet\\Test\\Units\\Domain\\DiscountTaxTest::test_force_pay")
            .await
            .unwrap();
    let buyer = fixtures.buyer().await.unwrap();
    let product = fixtures.item_discount_tax(Some(1), None).await.unwrap();
    assert_eq!(buyer.balance_int().await.unwrap(), 0);
    force_pay(&buyer, &product).await.unwrap();
    let fee = php_int(
        &laravel::resolve::<TaxService>()
            .await
            .unwrap()
            .get_fee(
                WalletTarget::Holder(&product),
                product.amount_product(&buyer).await.unwrap(),
            )
            .await
            .unwrap(),
    );
    assert_eq!(
        buyer.balance_int().await.unwrap(),
        -(native_item_amount(product.amount_product(&buyer).await.unwrap())
            - native_discount(product.personal_discount(&buyer).await.unwrap()))
            - fee
    );
    buyer
        .deposit(-buyer.balance_int().await.unwrap())
        .await
        .unwrap();
    assert_eq!(buyer.balance_int().await.unwrap(), 0);
    fixtures.finish().unwrap();
}

#[laravel::test(app=crate::support::create_app)]
async fn test_free_pay(_app: laravel::Application) {
    let fixtures = begin_case("Bavix\\Wallet\\Test\\Units\\Domain\\DiscountTaxTest::test_free_pay")
        .await
        .unwrap();
    let buyer = fixtures.buyer().await.unwrap();
    let product = fixtures.item_discount_tax(Some(1), None).await.unwrap();
    buyer.force_withdraw(1000).await.unwrap();
    assert_eq!(buyer.balance_int().await.unwrap(), -1000);
    let transfer = pay_free(&buyer, &product).await.unwrap();
    assert_eq!(
        transfer
            .deposit()
            .await
            .unwrap()
            .expect("source deposit relation")
            .transaction_type(),
        TransactionType::Deposit
    );
    assert_eq!(
        transfer
            .withdraw()
            .await
            .unwrap()
            .expect("source withdraw relation")
            .transaction_type(),
        TransactionType::Withdraw
    );
    assert_eq!(
        php_number_int(transfer.discount()),
        native_discount(product.personal_discount(&buyer).await.unwrap())
    );
    assert_eq!(php_number_int(transfer.fee()), 0);
    assert_eq!(buyer.balance_int().await.unwrap(), -1000);
    assert_eq!(balance_int(&product).await.unwrap(), 0);
    refund(&buyer, &product, false, false).await.unwrap();
    assert_eq!(buyer.balance_int().await.unwrap(), -1000);
    assert_eq!(balance_int(&product).await.unwrap(), 0);
    fixtures.finish().unwrap();
}

#[laravel::test(app=crate::support::create_app)]
async fn test_pay_free_out_of_stock(_app: laravel::Application) {
    let fixtures = begin_case(
        "Bavix\\Wallet\\Test\\Units\\Domain\\DiscountTaxTest::test_pay_free_out_of_stock",
    )
    .await
    .unwrap();
    let attempted: Result<(), ScenarioError> = async {
        let buyer = fixtures.buyer().await?;
        let product = fixtures.item_discount_tax(Some(1), None).await?;
        require_transfer(&pay_free(&buyer, &product).await?);
        pay_free(&buyer, &product).await?;
        Ok(())
    }
    .await;
    fixtures.finish().unwrap();
    expected_stock_error(attempted.expect_err("source ProductEnded expectation"));
}

#[laravel::test(app=crate::support::create_app)]
async fn test_pay_free_and_refund(_app: laravel::Application) {
    let fixtures =
        begin_case("Bavix\\Wallet\\Test\\Units\\Domain\\DiscountTaxTest::test_pay_free_and_refund")
            .await
            .unwrap();
    let buyer = fixtures.buyer().await.unwrap();
    let product = fixtures.item_discount_tax(Some(1), None).await.unwrap();
    assert_eq!(buyer.balance_int().await.unwrap(), 0);
    let transfer = pay_free(&buyer, &product).await.unwrap();
    assert_eq!(
        transfer
            .deposit()
            .await
            .unwrap()
            .expect("source deposit relation")
            .transaction_type(),
        TransactionType::Deposit
    );
    assert_eq!(
        transfer
            .withdraw()
            .await
            .unwrap()
            .expect("source withdraw relation")
            .transaction_type(),
        TransactionType::Withdraw
    );
    assert_eq!(buyer.balance_int().await.unwrap(), 0);
    assert_eq!(balance_int(&product).await.unwrap(), 0);
    refund(&buyer, &product, false, false).await.unwrap();
    assert_eq!(buyer.balance_int().await.unwrap(), 0);
    assert_eq!(balance_int(&product).await.unwrap(), 0);
    fixtures.finish().unwrap();
}

#[laravel::test(app=crate::support::create_app)]
async fn test_refund_personal_discount_and_tax(_app: laravel::Application) {
    let fixtures=begin_case("Bavix\\Wallet\\Test\\Units\\Domain\\DiscountTaxTest::test_refund_personal_discount_and_tax").await.unwrap();
    let buyer = fixtures.buyer().await.unwrap();
    let product = fixtures.item_discount_tax(None, None).await.unwrap();
    assert_eq!(buyer.balance_int().await.unwrap(), 0);
    let discount = laravel::resolve::<DiscountService>()
        .await
        .unwrap()
        .get_discount(WalletTarget::Holder(&buyer), WalletTarget::Holder(&product))
        .await
        .unwrap();
    let fee = php_int(
        &laravel::resolve::<TaxService>()
            .await
            .unwrap()
            .get_fee(
                WalletTarget::Holder(&product),
                product.amount_product(&buyer).await.unwrap(),
            )
            .await
            .unwrap(),
    );
    buyer
        .deposit(native_item_amount(product.amount_product(&buyer).await.unwrap()) + fee - discount)
        .await
        .unwrap();
    assert_eq!(
        buyer.balance_int().await.unwrap(),
        native_item_amount(product.amount_product(&buyer).await.unwrap()) + fee - discount
    );
    let transfer = pay(&buyer, &product, false).await.unwrap();
    require_transfer(&transfer);
    assert_eq!(transfer.status(), TransferStatus::Paid);
    assert_eq!(
        php_number_int(transfer.discount()),
        native_discount(product.personal_discount(&buyer).await.unwrap())
    );
    assert_eq!(php_number_int(transfer.fee()), fee);
    assert!(refund(&buyer, &product, false, false).await.unwrap());
    assert_eq!(
        buyer.balance_int().await.unwrap(),
        native_item_amount(product.amount_product(&buyer).await.unwrap())
            - native_discount(product.personal_discount(&buyer).await.unwrap())
    );
    assert_eq!(balance_int(&product).await.unwrap(), 0);
    transfer.refresh().await.unwrap();
    assert_eq!(transfer.status(), TransferStatus::Refund);
    assert!(!safe_refund(&buyer, &product, false, false).await.unwrap());
    assert_eq!(
        buyer.balance_int().await.unwrap(),
        native_item_amount(product.amount_product(&buyer).await.unwrap())
            - native_discount(product.personal_discount(&buyer).await.unwrap())
    );
    assert!(safe_pay(&buyer, &product, false).await.unwrap().is_none());
    buyer.deposit(fee).await.unwrap();
    let transfer = pay(&buyer, &product, false).await.unwrap();
    require_transfer(&transfer);
    assert_eq!(buyer.balance_int().await.unwrap(), 0);
    assert_eq!(
        balance_int(&product).await.unwrap(),
        native_item_amount(product.amount_product(&buyer).await.unwrap())
            - native_discount(product.personal_discount(&buyer).await.unwrap())
    );
    assert_eq!(transfer.status(), TransferStatus::Paid);
    assert!(refund(&buyer, &product, false, false).await.unwrap());
    assert_eq!(
        buyer.balance_int().await.unwrap(),
        native_item_amount(product.amount_product(&buyer).await.unwrap())
            - native_discount(product.personal_discount(&buyer).await.unwrap())
    );
    assert_eq!(balance_int(&product).await.unwrap(), 0);
    transfer.refresh().await.unwrap();
    assert_eq!(transfer.status(), TransferStatus::Refund);
    fixtures.finish().unwrap();
}
#[laravel::test(app=crate::support::create_app)]
async fn test_force_refund(_app: laravel::Application) {
    let fixtures =
        begin_case("Bavix\\Wallet\\Test\\Units\\Domain\\DiscountTaxTest::test_force_refund")
            .await
            .unwrap();
    let buyer = fixtures.buyer().await.unwrap();
    let product = fixtures.item_discount_tax(None, None).await.unwrap();
    assert_eq!(buyer.balance_int().await.unwrap(), 0);
    let discount = laravel::resolve::<DiscountService>()
        .await
        .unwrap()
        .get_discount(WalletTarget::Holder(&buyer), WalletTarget::Holder(&product))
        .await
        .unwrap();
    let fee = php_int(
        &laravel::resolve::<TaxService>()
            .await
            .unwrap()
            .get_fee(
                WalletTarget::Holder(&product),
                product.amount_product(&buyer).await.unwrap(),
            )
            .await
            .unwrap(),
    );
    buyer
        .deposit(native_item_amount(product.amount_product(&buyer).await.unwrap()) + fee - discount)
        .await
        .unwrap();
    let paid_price = buyer.balance().await.unwrap();
    assert_eq!(
        buyer.balance_int().await.unwrap(),
        native_item_amount(product.amount_product(&buyer).await.unwrap()) + fee - discount
    );
    let transfer = pay(&buyer, &product, false).await.unwrap();
    assert_eq!(buyer.balance_int().await.unwrap(), 0);
    assert_eq!(
        balance_int(&product).await.unwrap(),
        -transfer
            .withdraw()
            .await
            .unwrap()
            .expect("source withdraw relation")
            .amount_int()
            - fee
    );
    assert_eq!(
        php_number_int(transfer.discount()),
        native_discount(product.personal_discount(&buyer).await.unwrap())
    );
    assert_eq!(php_number_int(transfer.fee()), fee);
    withdraw(&product, balance(&product).await.unwrap())
        .await
        .unwrap();
    assert_eq!(balance_int(&product).await.unwrap(), 0);
    assert!(!safe_refund(&buyer, &product, false, false).await.unwrap());
    assert!(force_refund(&buyer, &product, false).await.unwrap());
    assert_eq!(
        php_int(&paid_price) - fee,
        -balance_int(&product).await.unwrap()
    );
    assert_eq!(
        balance_int(&product).await.unwrap(),
        -(native_item_amount(product.amount_product(&buyer).await.unwrap())
            - native_discount(product.personal_discount(&buyer).await.unwrap()))
    );
    assert_eq!(
        php_int(&paid_price) - fee,
        buyer.balance_int().await.unwrap()
    );
    deposit(&product, -balance_int(&product).await.unwrap())
        .await
        .unwrap();
    buyer
        .withdraw(buyer.balance().await.unwrap())
        .await
        .unwrap();
    assert_eq!(balance_int(&product).await.unwrap(), 0);
    assert_eq!(buyer.balance_int().await.unwrap(), 0);
    fixtures.finish().unwrap();
}
