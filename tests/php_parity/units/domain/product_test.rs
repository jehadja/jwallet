// Ported from bavix/laravel-wallet (MIT), commit 8d1b74ba3d24e98821fe4391633b7d910a91159a.
// Source: tests/Units/Domain/ProductTest.php.
use crate::support::{
    buyers::Buyer, fixture_inputs::begin_case, items::Item, php_message_strict_pattern,
};
use jwallet::{
    Error, ErrorKind, MinorAmount,
    models::{ModelOwner, Transaction, TransactionType, Transfer, Wallet, WalletOwner},
    payment::PaymentService,
    product::{Customer, Product},
    transfer::TransferStatus,
    wallet::WalletService,
};
use std::sync::Arc;
type ScenarioError = Box<dyn std::error::Error + Send + Sync>;
fn require_transaction(_: &Arc<Transaction>) {}
fn require_transfer(_: &Arc<Transfer>) {}
fn require_wallet(_: &Arc<Wallet>) {}
fn native_item_amount(value: MinorAmount) -> i64 {
    match value {
        MinorAmount::Integer(value) => value,
        MinorAmount::Text(_) => panic!("source Item price policy returns a native integer"),
    }
}
async fn pay(customer: &dyn Customer, product: &dyn Product) -> Result<Arc<Transfer>, Error> {
    laravel::resolve::<PaymentService>()
        .await
        .map_err(Error::from_framework_transport)?
        .pay(customer, product, false)
        .await
}
async fn safe_pay(
    customer: &dyn Customer,
    product: &dyn Product,
) -> Result<Option<Arc<Transfer>>, Error> {
    laravel::resolve::<PaymentService>()
        .await
        .map_err(Error::from_framework_transport)?
        .safe_pay(customer, product, false)
        .await
}
async fn pay_free(customer: &dyn Customer, product: &dyn Product) -> Result<Arc<Transfer>, Error> {
    laravel::resolve::<PaymentService>()
        .await
        .map_err(Error::from_framework_transport)?
        .pay_free(customer, product)
        .await
}
async fn force_pay(customer: &dyn Customer, product: &dyn Product) -> Result<Arc<Transfer>, Error> {
    laravel::resolve::<PaymentService>()
        .await
        .map_err(Error::from_framework_transport)?
        .force_pay(customer, product)
        .await
}
async fn refund(customer: &dyn Customer, product: &dyn Product) -> Result<bool, Error> {
    laravel::resolve::<PaymentService>()
        .await
        .map_err(Error::from_framework_transport)?
        .refund(customer, product, false, false)
        .await
}
async fn safe_refund(customer: &dyn Customer, product: &dyn Product) -> Result<bool, Error> {
    laravel::resolve::<PaymentService>()
        .await
        .map_err(Error::from_framework_transport)?
        .safe_refund(customer, product, false, false)
        .await
}
async fn force_refund(customer: &dyn Customer, product: &dyn Product) -> Result<bool, Error> {
    laravel::resolve::<PaymentService>()
        .await
        .map_err(Error::from_framework_transport)?
        .force_refund(customer, product, false)
        .await
}
async fn balance_int(owner: &dyn WalletOwner) -> Result<i64, Error> {
    laravel::resolve::<WalletService>()
        .await
        .map_err(Error::from_framework_transport)?
        .balance_int(owner)
        .await
}
async fn wallet(owner: &dyn ModelOwner) -> Result<Arc<Wallet>, Error> {
    laravel::resolve::<WalletService>()
        .await
        .map_err(Error::from_framework_transport)?
        .wallet_for(owner)
        .await
}
async fn deposit(
    owner: &dyn WalletOwner,
    amount: impl Into<MinorAmount>,
) -> Result<Arc<Transaction>, Error> {
    laravel::resolve::<WalletService>()
        .await
        .map_err(Error::from_framework_transport)?
        .deposit(owner, amount, None, true)
        .await
}
async fn withdraw(
    owner: &dyn WalletOwner,
    amount: impl Into<MinorAmount>,
) -> Result<Arc<Transaction>, Error> {
    laravel::resolve::<WalletService>()
        .await
        .map_err(Error::from_framework_transport)?
        .withdraw(owner, amount, None, true)
        .await
}
fn expected_stock_error(failure: ScenarioError) {
    let error = failure
        .downcast_ref::<Error>()
        .expect("source package ProductEnded identity");
    assert_eq!(error.kind(), ErrorKind::ProductEnded);
    assert_eq!(error.code(), "32");
    assert!(php_message_strict_pattern(
        "The product is out of stock",
        error.message()
    ));
}

#[laravel::test(app=crate::support::create_app)]
async fn test_pay(_app: laravel::Application) {
    let fixtures = begin_case("Bavix\\Wallet\\Test\\Units\\Domain\\ProductTest::test_pay")
        .await
        .unwrap();
    let buyer = fixtures.buyer().await.unwrap();
    let product = fixtures.item(Some(1), None).await.unwrap();
    assert_eq!(buyer.balance_int().await.unwrap(), 0);
    buyer
        .deposit(product.amount_product(&buyer).await.unwrap())
        .await
        .unwrap();
    assert_eq!(
        MinorAmount::Integer(buyer.balance_int().await.unwrap()),
        product.amount_product(&buyer).await.unwrap()
    );
    let transfer = pay(&buyer, &product).await.unwrap();
    require_transfer(&transfer);
    assert_eq!(transfer.status(), TransferStatus::Paid);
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
            .is::<Item>()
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
            .is::<Item>()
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
    assert_eq!(buyer.balance_int().await.unwrap(), 0);
    assert!(safe_pay(&buyer, &product).await.unwrap().is_none());
    fixtures.finish().unwrap();
}

#[laravel::test(app=crate::support::create_app)]
async fn test_refund(_app: laravel::Application) {
    let fixtures = begin_case("Bavix\\Wallet\\Test\\Units\\Domain\\ProductTest::test_refund")
        .await
        .unwrap();
    let buyer = fixtures.buyer().await.unwrap();
    let product = fixtures.item(Some(1), None).await.unwrap();
    assert_eq!(buyer.balance_int().await.unwrap(), 0);
    buyer
        .deposit(product.amount_product(&buyer).await.unwrap())
        .await
        .unwrap();
    assert_eq!(
        product.amount_product(&buyer).await.unwrap(),
        MinorAmount::Integer(buyer.balance_int().await.unwrap())
    );
    let transfer = pay(&buyer, &product).await.unwrap();
    require_transfer(&transfer);
    assert_eq!(transfer.status(), TransferStatus::Paid);
    assert!(refund(&buyer, &product).await.unwrap());
    assert_eq!(
        product.amount_product(&buyer).await.unwrap(),
        MinorAmount::Integer(buyer.balance_int().await.unwrap())
    );
    assert_eq!(balance_int(&product).await.unwrap(), 0);
    transfer.refresh().await.unwrap();
    assert_eq!(transfer.status(), TransferStatus::Refund);
    assert!(!safe_refund(&buyer, &product).await.unwrap());
    assert_eq!(
        product.amount_product(&buyer).await.unwrap(),
        MinorAmount::Integer(buyer.balance_int().await.unwrap())
    );
    let transfer = pay(&buyer, &product).await.unwrap();
    require_transfer(&transfer);
    assert_eq!(buyer.balance_int().await.unwrap(), 0);
    assert_eq!(
        product.amount_product(&buyer).await.unwrap(),
        MinorAmount::Integer(balance_int(&product).await.unwrap())
    );
    assert_eq!(transfer.status(), TransferStatus::Paid);
    assert!(refund(&buyer, &product).await.unwrap());
    assert_eq!(
        product.amount_product(&buyer).await.unwrap(),
        MinorAmount::Integer(buyer.balance_int().await.unwrap())
    );
    assert_eq!(balance_int(&product).await.unwrap(), 0);
    transfer.refresh().await.unwrap();
    assert_eq!(transfer.status(), TransferStatus::Refund);
    fixtures.finish().unwrap();
}
#[laravel::test(app=crate::support::create_app)]
async fn test_force_refund(_app: laravel::Application) {
    let fixtures = begin_case("Bavix\\Wallet\\Test\\Units\\Domain\\ProductTest::test_force_refund")
        .await
        .unwrap();
    let buyer = fixtures.buyer().await.unwrap();
    let product = fixtures.item(Some(1), None).await.unwrap();
    assert_eq!(buyer.balance_int().await.unwrap(), 0);
    buyer
        .deposit(product.amount_product(&buyer).await.unwrap())
        .await
        .unwrap();
    assert_eq!(
        product.amount_product(&buyer).await.unwrap(),
        MinorAmount::Integer(buyer.balance_int().await.unwrap())
    );
    pay(&buyer, &product).await.unwrap();
    assert_eq!(buyer.balance_int().await.unwrap(), 0);
    assert_eq!(
        product.amount_product(&buyer).await.unwrap(),
        MinorAmount::Integer(balance_int(&product).await.unwrap())
    );
    withdraw(&product, balance_int(&product).await.unwrap())
        .await
        .unwrap();
    assert_eq!(balance_int(&product).await.unwrap(), 0);
    assert!(!safe_refund(&buyer, &product).await.unwrap());
    assert!(force_refund(&buyer, &product).await.unwrap());
    assert_eq!(
        -native_item_amount(product.amount_product(&buyer).await.unwrap()),
        balance_int(&product).await.unwrap()
    );
    assert_eq!(
        product.amount_product(&buyer).await.unwrap(),
        MinorAmount::Integer(buyer.balance_int().await.unwrap())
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
#[laravel::test(app=crate::support::create_app)]
async fn test_out_of_stock(_app: laravel::Application) {
    let fixtures = begin_case("Bavix\\Wallet\\Test\\Units\\Domain\\ProductTest::test_out_of_stock")
        .await
        .unwrap();
    let attempted: Result<(), ScenarioError> = async {
        let buyer = fixtures.buyer().await?;
        let product = fixtures.item(Some(1), None).await?;
        buyer.deposit(product.amount_product(&buyer).await?).await?;
        pay(&buyer, &product).await?;
        pay(&buyer, &product).await?;
        Ok(())
    }
    .await;
    fixtures.finish().unwrap();
    expected_stock_error(attempted.expect_err("source ProductEnded expectation"));
}
#[laravel::test(app=crate::support::create_app)]
async fn test_force_pay(_app: laravel::Application) {
    let fixtures = begin_case("Bavix\\Wallet\\Test\\Units\\Domain\\ProductTest::test_force_pay")
        .await
        .unwrap();
    let buyer = fixtures.buyer().await.unwrap();
    let product = fixtures.item(Some(1), None).await.unwrap();
    assert_eq!(buyer.balance_int().await.unwrap(), 0);
    force_pay(&buyer, &product).await.unwrap();
    assert_eq!(
        -native_item_amount(product.amount_product(&buyer).await.unwrap()),
        buyer.balance_int().await.unwrap()
    );
    buyer
        .deposit(-buyer.balance_int().await.unwrap())
        .await
        .unwrap();
    assert_eq!(buyer.balance_int().await.unwrap(), 0);
    fixtures.finish().unwrap();
}
#[laravel::test(app=crate::support::create_app)]
async fn test_pay_free(_app: laravel::Application) {
    let fixtures = begin_case("Bavix\\Wallet\\Test\\Units\\Domain\\ProductTest::test_pay_free")
        .await
        .unwrap();
    let buyer = fixtures.buyer().await.unwrap();
    let product = fixtures.item(Some(1), None).await.unwrap();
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
    refund(&buyer, &product).await.unwrap();
    assert_eq!(buyer.balance_int().await.unwrap(), 0);
    assert_eq!(balance_int(&product).await.unwrap(), 0);
    fixtures.finish().unwrap();
}
#[laravel::test(app=crate::support::create_app)]
async fn test_free_pay(_app: laravel::Application) {
    let fixtures = begin_case("Bavix\\Wallet\\Test\\Units\\Domain\\ProductTest::test_free_pay")
        .await
        .unwrap();
    let buyer = fixtures.buyer().await.unwrap();
    let product = fixtures.item(Some(1), None).await.unwrap();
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
    assert_eq!(buyer.balance_int().await.unwrap(), -1000);
    assert_eq!(balance_int(&product).await.unwrap(), 0);
    refund(&buyer, &product).await.unwrap();
    assert_eq!(buyer.balance_int().await.unwrap(), -1000);
    assert_eq!(balance_int(&product).await.unwrap(), 0);
    fixtures.finish().unwrap();
}
#[laravel::test(app=crate::support::create_app)]
async fn test_pay_free_out_of_stock(_app: laravel::Application) {
    let fixtures =
        begin_case("Bavix\\Wallet\\Test\\Units\\Domain\\ProductTest::test_pay_free_out_of_stock")
            .await
            .unwrap();
    let attempted: Result<(), ScenarioError> = async {
        let buyer = fixtures.buyer().await?;
        let product = fixtures.item(Some(1), None).await?;
        require_transfer(&pay_free(&buyer, &product).await?);
        pay_free(&buyer, &product).await?;
        Ok(())
    }
    .await;
    fixtures.finish().unwrap();
    expected_stock_error(attempted.expect_err("source ProductEnded expectation"));
}
#[laravel::test(app=crate::support::create_app)]
async fn test_pay_custom_price(_app: laravel::Application) {
    let fixtures =
        begin_case("Bavix\\Wallet\\Test\\Units\\Domain\\ProductTest::test_pay_custom_price")
            .await
            .unwrap();
    let buyer = fixtures.buyer().await.unwrap();
    let product_in = fixtures.item(Some(2), Some(5_000)).await.unwrap();
    let product_outside = fixtures.item(Some(2), Some(5_000)).await.unwrap();
    assert_eq!(buyer.balance_int().await.unwrap(), 0);
    buyer.deposit(6_000 + buyer.key()).await.unwrap();
    assert_eq!(buyer.balance_int().await.unwrap(), 6_000 + buyer.key());
    let cart = laravel::resolve::<jwallet::cart::Cart<'static>>()
        .await
        .unwrap()
        .with_item(&product_in, 1, Some(1_000.into()), None)
        .unwrap()
        .with_item(&product_in, 1, None, None)
        .unwrap();
    assert_eq!(
        crate::support::php_int(&cart.get_total(&buyer).await.unwrap()),
        6_000 + buyer.key()
    );
    let transfers = laravel::resolve::<PaymentService>()
        .await
        .unwrap()
        .pay_cart(&buyer, &cart, false)
        .await
        .unwrap();
    assert_eq!(cart.get_quantity(&product_outside).unwrap(), 0);
    assert_eq!(cart.get_quantity(&product_in).unwrap(), 2);
    assert_eq!(buyer.balance_int().await.unwrap(), 0);
    assert_eq!(transfers.len(), 2);
    assert!(
        laravel::resolve::<PaymentService>()
            .await
            .unwrap()
            .refund_cart(&buyer, &cart, false, false)
            .await
            .unwrap()
    );
    fixtures.finish().unwrap();
}

#[laravel::test(app=crate::support::create_app)]
async fn test_product_multi_wallet(_app: laravel::Application) {
    let fixtures =
        begin_case("Bavix\\Wallet\\Test\\Units\\Domain\\ProductTest::test_product_multi_wallet")
            .await
            .unwrap();
    let buyer = fixtures.buyer().await.unwrap();
    let product = fixtures.item_wallet(Some(1), None).await.unwrap();
    assert_eq!(buyer.balance_int().await.unwrap(), 0);
    buyer
        .deposit(product.amount_product(&buyer).await.unwrap())
        .await
        .unwrap();
    assert_eq!(
        super::commerce_support::php_minor_string(product.amount_product(&buyer).await.unwrap()),
        buyer.balance().await.unwrap()
    );
    laravel::resolve::<WalletService>()
        .await
        .unwrap()
        .create_wallet(
            &product,
            vec![(
                "name".into(),
                jwallet::records::AttributeValue::Text("testing".into()),
            )],
        )
        .await
        .unwrap();
    laravel::resolve::<jwallet::database::DatabaseService>()
        .await
        .unwrap()
        .transaction(async || {
            let transfer = pay(&buyer, &product).await?;
            let receiving = laravel::resolve::<WalletService>()
                .await
                .map_err(Error::from_framework_transport)?
                .get_wallet_or_fail(&product, "testing")
                .await?;
            super::commerce_support::transfer(
                jwallet::models::WalletTarget::Holder(&product),
                jwallet::models::WalletTarget::Wallet(&receiving),
                transfer
                    .deposit()
                    .await?
                    .expect("source deposit relation")
                    .amount(),
                Some(jwallet::transfer::TransferExtra::Metadata(
                    transfer.to_array().await?,
                )),
            )
            .await?;
            Ok(())
        })
        .await
        .unwrap();
    assert_eq!(balance_int(&product).await.unwrap(), 0);
    assert_eq!(buyer.balance_int().await.unwrap(), 0);
    assert_eq!(
        super::commerce_support::php_minor_string(product.amount_product(&buyer).await.unwrap()),
        laravel::resolve::<WalletService>()
            .await
            .unwrap()
            .get_wallet_or_fail(&product, "testing")
            .await
            .unwrap()
            .balance()
            .await
            .unwrap()
    );
    fixtures.finish().unwrap();
}
