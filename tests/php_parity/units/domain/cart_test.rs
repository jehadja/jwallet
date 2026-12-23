// Ported from bavix/laravel-wallet (MIT), commit 8d1b74ba3d24e98821fe4391633b7d910a91159a.
// Source: tests/Units/Domain/CartTest.php.
#[laravel::test(app=crate::support::create_app)]
async fn test_cart_get_basket_dto_cart_empty(_app: laravel::Application) {
    let fixtures = crate::support::fixture_inputs::begin_case(
        "Bavix\\Wallet\\Test\\Units\\Domain\\CartTest::test_cart_get_basket_dto_cart_empty",
    )
    .await
    .unwrap();
    let attempted: Result<(), Box<dyn std::error::Error + Send + Sync>> = async {
        laravel::resolve::<jwallet::cart::Cart<'static>>()
            .await
            .map_err(jwallet::Error::from_framework_transport)?
            .get_basket_dto()?;
        Ok(())
    }
    .await;
    fixtures.finish().unwrap();
    let failure = attempted.expect_err("source CartEmpty expectation");
    let error = failure
        .downcast_ref::<jwallet::Error>()
        .expect("actual package error identity");
    assert_eq!(error.kind(), jwallet::ErrorKind::CartEmpty);
    assert_eq!(error.code(), "128");
}

use crate::support::{fixture_inputs::begin_case, php_array_same};
use jwallet::basket::BasketContract;
use jwallet::{
    Error, MinorAmount,
    cart::Cart,
    models::{ModelOwner, Transaction, Transfer, WalletOwner},
    payment::PaymentService,
    product::{Customer, Product},
    transfer::TransferStatus,
    wallet::WalletService,
};
use serde_json::json;
use std::sync::Arc;
type ScenarioError = Box<dyn std::error::Error + Send + Sync>;
fn require_product(_: &dyn Product) {}
fn require_transaction(_: &Arc<Transaction>) {}
async fn balance_int(product: &dyn WalletOwner) -> Result<i64, Error> {
    laravel::resolve::<WalletService>()
        .await
        .map_err(Error::from_framework_transport)?
        .balance_int(product)
        .await
}
async fn balance(product: &dyn WalletOwner) -> Result<String, Error> {
    laravel::resolve::<WalletService>()
        .await
        .map_err(Error::from_framework_transport)?
        .balance(product)
        .await
}
fn native_item_amount(value: MinorAmount) -> i64 {
    match value {
        MinorAmount::Integer(value) => value,
        MinorAmount::Text(_) => panic!("source concrete Item amount is a native integer"),
    }
}
fn php_minor_string(value: MinorAmount) -> String {
    match value {
        MinorAmount::Integer(value) => value.to_string(),
        MinorAmount::Text(value) => value,
    }
}
async fn pay_cart(
    customer: &dyn Customer,
    cart: &Cart<'_>,
) -> Result<Vec<(String, Arc<Transfer>)>, Error> {
    laravel::resolve::<PaymentService>()
        .await
        .map_err(Error::from_framework_transport)?
        .pay_cart(customer, cart, false)
        .await
}
async fn refund_cart(customer: &dyn Customer, cart: &Cart<'_>) -> Result<bool, Error> {
    laravel::resolve::<PaymentService>()
        .await
        .map_err(Error::from_framework_transport)?
        .refund_cart(customer, cart, false, false)
        .await
}
async fn already(
    customer: &dyn Customer,
    basket: &dyn BasketContract,
) -> Result<Vec<Arc<Transfer>>, Error> {
    laravel::resolve::<jwallet::purchase::PurchaseService>()
        .await
        .map_err(Error::from_framework_transport)?
        .already(customer, basket, false)
        .await
}

#[laravel::test(app=crate::support::create_app)]
async fn test_cart_clone(_app: laravel::Application) {
    let fixtures = begin_case("Bavix\\Wallet\\Test\\Units\\Domain\\CartTest::test_cart_clone")
        .await
        .unwrap();
    let product = fixtures.item_meta(Some(1), None).await.unwrap();
    let cart = laravel::resolve::<Cart<'static>>().await.unwrap();
    let cart_with_items = cart.with_items(vec![&product]).unwrap();
    let cart_with_meta = cart
        .with_meta(json!({"product_id":product.record.id}))
        .unwrap()
        .with_extra(json!({"products":cart_with_items.get_items().unwrap().len()}))
        .unwrap();
    assert!(cart.get_items().unwrap().is_empty());
    assert_eq!(cart_with_items.get_items().unwrap().len(), 1);
    assert!(php_array_same(&json!([]), &cart.get_meta()));
    assert!(php_array_same(
        &json!({"product_id":product.record.id}),
        &cart_with_meta.get_meta()
    ));
    assert!(php_array_same(
        &json!({"products":cart_with_items.get_items().unwrap().len()}),
        &cart_with_meta.get_extra().expect("source nonnull extra")
    ));
    fixtures.finish().unwrap();
}

#[laravel::test(app=crate::support::create_app)]
async fn test_cart_meta(_app: laravel::Application) {
    let fixtures = begin_case("Bavix\\Wallet\\Test\\Units\\Domain\\CartTest::test_cart_meta")
        .await
        .unwrap();
    let buyer = fixtures.buyer().await.unwrap();
    let product = fixtures.item_meta(Some(1), None).await.unwrap();
    let expected = "pay";
    let cart = laravel::resolve::<Cart<'static>>()
        .await
        .unwrap()
        .with_items(vec![&product])
        .unwrap()
        .with_meta(json!({"type":expected}))
        .unwrap();
    assert_eq!(buyer.balance_int().await.unwrap(), 0);
    require_transaction(
        &buyer
            .deposit(cart.get_total(&buyer).await.unwrap())
            .await
            .unwrap(),
    );
    let transfers = pay_cart(&buyer, &cart).await.unwrap();
    assert_eq!(transfers.len(), 1);
    let transfer = &transfers.first().expect("source current transfer").1;
    let transactions = [
        transfer
            .deposit()
            .await
            .unwrap()
            .expect("source deposit relation"),
        transfer
            .withdraw()
            .await
            .unwrap()
            .expect("source withdraw relation"),
    ];
    for transaction in transactions {
        let meta = transaction.meta().expect("source nonnull metadata");
        assert_eq!(meta["price"], json!(product.record.price));
        assert_eq!(meta["name"], json!(product.record.name));
        assert_eq!(meta["type"], json!(expected));
    }
    fixtures.finish().unwrap();
}

#[laravel::test(app=crate::support::create_app)]
async fn test_cart_meta_item_no_meta(_app: laravel::Application) {
    let fixtures =
        begin_case("Bavix\\Wallet\\Test\\Units\\Domain\\CartTest::test_cart_meta_item_no_meta")
            .await
            .unwrap();
    let buyer = fixtures.buyer().await.unwrap();
    let product = fixtures.item(Some(1), None).await.unwrap();
    let expected = "pay";
    let cart = laravel::resolve::<Cart<'static>>()
        .await
        .unwrap()
        .with_items(vec![&product])
        .unwrap()
        .with_meta(json!({"type":expected}))
        .unwrap();
    assert_eq!(buyer.balance_int().await.unwrap(), 0);
    require_transaction(
        &buyer
            .deposit(cart.get_total(&buyer).await.unwrap())
            .await
            .unwrap(),
    );
    let transfers = pay_cart(&buyer, &cart).await.unwrap();
    assert_eq!(transfers.len(), 1);
    let transfer = &transfers.first().expect("source current transfer").1;
    let transactions = [
        transfer
            .deposit()
            .await
            .unwrap()
            .expect("source deposit relation"),
        transfer
            .withdraw()
            .await
            .unwrap()
            .expect("source withdraw relation"),
    ];
    for transaction in transactions {
        let meta = transaction.meta().expect("source nonnull metadata");
        assert_eq!(
            meta.as_object()
                .expect("source one string-key PHP array")
                .len(),
            1
        );
        assert_eq!(meta["type"], json!(expected));
    }
    fixtures.finish().unwrap();
}

#[laravel::test(app=crate::support::create_app)]
async fn test_pay(_app: laravel::Application) {
    let fixtures = begin_case("Bavix\\Wallet\\Test\\Units\\Domain\\CartTest::test_pay")
        .await
        .unwrap();
    let buyer = fixtures.buyer().await.unwrap();
    let mut products = Vec::new();
    for _ in 0..10 {
        products.push(fixtures.item(Some(1), None).await.unwrap());
    }
    let cart = laravel::resolve::<Cart<'static>>()
        .await
        .unwrap()
        .with_items(products.iter().map(|p| p as &dyn Product).collect())
        .unwrap();
    for product in cart.get_items().unwrap() {
        assert_eq!(balance_int(product).await.unwrap(), 0);
    }
    assert_eq!(
        buyer.balance().await.unwrap(),
        buyer.wallet().await.unwrap().balance().await.unwrap()
    );
    require_transaction(
        &buyer
            .deposit(cart.get_total(&buyer).await.unwrap())
            .await
            .unwrap(),
    );
    assert_eq!(
        buyer.balance().await.unwrap(),
        buyer.wallet().await.unwrap().balance().await.unwrap()
    );
    let transfers = pay_cart(&buyer, &cart).await.unwrap();
    assert_eq!(i64::try_from(transfers.len()).unwrap(), cart.count());
    assert!(
        !already(&buyer, &cart.get_basket_dto().unwrap())
            .await
            .unwrap()
            .is_empty()
    );
    assert_eq!(buyer.balance_int().await.unwrap(), 0);
    for (_, transfer) in &transfers {
        assert_eq!(transfer.status(), TransferStatus::Paid);
        assert!(transfer.status_last().is_none());
    }
    for product in cart.get_items().unwrap() {
        assert_eq!(
            balance(product).await.unwrap(),
            php_minor_string(product.amount_product(&buyer).await.unwrap())
        );
    }
    assert!(refund_cart(&buyer, &cart).await.unwrap());
    for (_, transfer) in &transfers {
        transfer.refresh().await.unwrap();
        assert_eq!(transfer.status(), TransferStatus::Refund);
        assert_eq!(transfer.status_last(), Some(TransferStatus::Paid));
    }
    fixtures.finish().unwrap();
}

#[laravel::test(app=crate::support::create_app)]
async fn test_cart_quantity(_app: laravel::Application) {
    let fixtures = begin_case("Bavix\\Wallet\\Test\\Units\\Domain\\CartTest::test_cart_quantity")
        .await
        .unwrap();
    let buyer = fixtures.buyer().await.unwrap();
    let mut products = Vec::new();
    for _ in 0..10 {
        products.push(fixtures.item(Some(10), None).await.unwrap());
    }
    let mut cart = (*laravel::resolve::<Cart<'static>>().await.unwrap()).clone();
    let mut amount = 0_i64;
    let mut price = 0_i64;
    let products_count = products.len();
    for product in products.iter().take(products_count - 1) {
        require_product(product);
        let rnd = fixtures.test_random(1, 5).unwrap();
        cart = cart.with_item(product, rnd, None, None).unwrap();
        price += native_item_amount(product.amount_product(&buyer).await.unwrap()) * rnd;
        amount += rnd;
    }
    buyer.deposit(price).await.unwrap();
    assert_eq!(
        i64::try_from(cart.get_items().unwrap().len()).unwrap(),
        amount
    );
    let transfers = pay_cart(&buyer, &cart).await.unwrap();
    assert_eq!(i64::try_from(transfers.len()).unwrap(), amount);
    assert!(refund_cart(&buyer, &cart).await.unwrap());
    for (_, transfer) in &transfers {
        transfer.refresh().await.unwrap();
        assert_eq!(transfer.status(), TransferStatus::Refund);
    }
    fixtures.finish().unwrap();
}

#[laravel::test(app=crate::support::create_app)]
async fn test_model_not_found_exception(_app: laravel::Application) {
    let fixtures =
        begin_case("Bavix\\Wallet\\Test\\Units\\Domain\\CartTest::test_model_not_found_exception")
            .await
            .unwrap();
    let attempted: Result<(), ScenarioError> = async {
        let buyer = fixtures.buyer().await?;
        let mut products = Vec::new();
        for _ in 0..10 {
            products.push(fixtures.item(Some(10), None).await?);
        }
        let mut cart = (*laravel::resolve::<Cart<'static>>()
            .await
            .map_err(Error::from_framework_transport)?)
        .clone();
        let mut total = 0_i64;
        let products_count = products.len();
        for product in products.iter().take(products_count - 1) {
            require_product(product);
            let rnd = fixtures.test_random(1, 5)?;
            cart = cart.with_item(product, rnd, None, None)?;
            buyer
                .deposit(native_item_amount(product.amount_product(&buyer).await?) * rnd)
                .await?;
            total += rnd;
        }
        assert_eq!(i64::try_from(cart.get_items()?.len()).unwrap(), total);
        assert_eq!(cart.get_basket_dto()?.items().len(), products.len() - 1);
        assert_eq!(
            i64::try_from(
                cart.get_basket_dto()?
                    .cursor()
                    .collect::<Result<Vec<_>, _>>()?
                    .len()
            )
            .unwrap(),
            total
        );
        assert_eq!(cart.get_basket_dto()?.total()?, total);
        let transfers = pay_cart(&buyer, &cart).await?;
        assert_eq!(i64::try_from(transfers.len()).unwrap(), total);
        let refund_cart_all = laravel::resolve::<Cart<'static>>()
            .await
            .map_err(Error::from_framework_transport)?
            .with_items(products.iter().map(|p| p as &dyn Product).collect())?;
        refund_cart(&buyer, &refund_cart_all).await?;
        Ok(())
    }
    .await;
    fixtures.finish().unwrap();
    let failure = attempted.expect_err("source ModelNotFound expectation");
    let error = failure
        .downcast_ref::<Error>()
        .expect("source logical package error identity");
    assert_eq!(error.kind(), jwallet::ErrorKind::ModelNotFound);
    assert_eq!(error.code(), "2048");
}

#[laravel::test(app=crate::support::create_app)]
async fn test_bought_goods(_app: laravel::Application) {
    let fixtures = begin_case("Bavix\\Wallet\\Test\\Units\\Domain\\CartTest::test_bought_goods")
        .await
        .unwrap();
    let buyer = fixtures.buyer().await.unwrap();
    let mut products = Vec::new();
    for _ in 0..10 {
        products.push(fixtures.item(Some(10), None).await.unwrap());
    }
    let mut cart = (*laravel::resolve::<Cart<'static>>().await.unwrap()).clone();
    let mut total = Vec::new();
    for product in &products {
        let quantity = fixtures.test_random(1, 5).unwrap();
        cart = cart.with_item(product, quantity, None, None).unwrap();
        buyer
            .deposit(native_item_amount(product.amount_product(&buyer).await.unwrap()) * quantity)
            .await
            .unwrap();
        total.push((ModelOwner::holder_ref(product).key.clone(), quantity));
    }
    let transfers = pay_cart(&buyer, &cart).await.unwrap();
    assert_eq!(
        i64::try_from(transfers.len()).unwrap(),
        total.iter().map(|(_, quantity)| *quantity).sum::<i64>()
    );
    for product in &products {
        let count = product
            .bought_goods(&[buyer.wallet().await.unwrap().key()])
            .await
            .unwrap()
            .count()
            .await
            .unwrap();
        let expected = total
            .iter()
            .find(|(key, _)| key == &ModelOwner::holder_ref(product).key)
            .expect("source keyed quantity")
            .1;
        assert_eq!(i64::try_from(count).unwrap(), expected);
    }
    fixtures.finish().unwrap();
}

fn php_raw_balance_int(value: Option<jwallet::records::AttributeValue>) -> i64 {
    use jwallet::records::AttributeValue;
    match value {
        None | Some(AttributeValue::Null) => 0,
        Some(AttributeValue::Integer(value)) => value,
        Some(AttributeValue::Text(value)) => crate::support::php_int(&value),
        Some(AttributeValue::LegacyFloat(value)) => {
            crate::support::php_number_int(jwallet::NumberInput::LegacyFloat(value))
        }
        Some(AttributeValue::Bool(value)) => i64::from(value),
        Some(_) => panic!("unsupported non-scalar raw SQL balance observation"),
    }
}
#[laravel::test(app=crate::support::create_app)]
async fn test_withdrawal(_app: laravel::Application) {
    let fixtures = begin_case("Bavix\\Wallet\\Test\\Units\\Domain\\CartTest::test_withdrawal")
        .await
        .unwrap();
    let transaction_level = crate::support::native_transaction_is_active()
        .await
        .unwrap();
    assert!(!transaction_level);
    let buyer = fixtures.buyer().await.unwrap();
    let product = fixtures.item(Some(1), None).await.unwrap();
    let cart = laravel::resolve::<Cart<'static>>()
        .await
        .unwrap()
        .with_item(&product, 1, None, None)
        .unwrap();
    for item in cart.get_items().unwrap() {
        assert_eq!(balance_int(item).await.unwrap(), 0);
    }
    let math = jwallet::math::Math::from(
        laravel::resolve::<dyn jwallet::math::MathOperations>()
            .await
            .unwrap(),
    );
    assert_eq!(
        buyer.balance().await.unwrap(),
        buyer.wallet().await.unwrap().balance().await.unwrap()
    );
    require_transaction(
        &buyer
            .deposit(cart.get_total(&buyer).await.unwrap())
            .await
            .unwrap(),
    );
    assert_eq!(
        math.compare(
            cart.get_total(&buyer).await.unwrap(),
            buyer.balance().await.unwrap()
        )
        .unwrap(),
        0
    );
    assert_eq!(
        buyer.balance().await.unwrap(),
        buyer.wallet().await.unwrap().balance().await.unwrap()
    );
    let transfers = pay_cart(&buyer, &cart).await.unwrap();
    assert_eq!(i64::try_from(transfers.len()).unwrap(), cart.count());
    assert!(
        !already(&buyer, &cart.get_basket_dto().unwrap())
            .await
            .unwrap()
            .is_empty()
    );
    assert_eq!(buyer.balance_int().await.unwrap(), 0);
    for (_, transfer) in &transfers {
        assert_eq!(transfer.status(), TransferStatus::Paid);
    }
    for product in cart.get_items().unwrap() {
        assert_eq!(
            balance(product).await.unwrap(),
            php_minor_string(product.amount_product(&buyer).await.unwrap())
        );
    }
    assert!(refund_cart(&buyer, &cart).await.unwrap());
    assert_eq!(
        math.compare(
            cart.get_total(&buyer).await.unwrap(),
            buyer.balance().await.unwrap()
        )
        .unwrap(),
        0
    );
    assert_eq!(
        crate::support::native_transaction_is_active()
            .await
            .unwrap(),
        transaction_level
    );
    for (_, transfer) in &transfers {
        transfer.refresh().await.unwrap();
        assert_eq!(transfer.status(), TransferStatus::Refund);
    }
    let withdraw = buyer
        .withdraw(buyer.balance().await.unwrap())
        .await
        .unwrap();
    require_transaction(&withdraw);
    assert_eq!(buyer.balance_int().await.unwrap(), 0);
    let logical_table = buyer.wallet().await.unwrap().get_table();
    let raw_balance = crate::support::wallet_balance_value(
        &logical_table,
        buyer.wallet().await.unwrap().key().as_ref(),
    )
    .await
    .unwrap();
    assert_eq!(php_raw_balance_int(raw_balance), 0);
    fixtures.finish().unwrap();
}
