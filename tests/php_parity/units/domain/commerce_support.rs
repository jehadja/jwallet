//! Test-side forwarding of source model traits to the agreed production services.
//! These helpers perform no wallet calculation, fixture fabrication or expected-output generation.
use jwallet::{
    Error, MinorAmount,
    models::{ModelOwner, Transaction, Transfer, Wallet, WalletOwner, WalletTarget},
    payment::PaymentService,
    product::{Customer, Product},
    wallet::WalletService,
};
use std::sync::Arc;
pub type ScenarioError = Box<dyn std::error::Error + Send + Sync>;
pub fn require_transfer(_: &Arc<Transfer>) {}
pub fn require_transaction(_: &Arc<Transaction>) {}
pub fn require_wallet(_: &Arc<Wallet>) {}
pub fn native_item_amount(value: MinorAmount) -> i64 {
    match value {
        MinorAmount::Integer(value) => value,
        MinorAmount::Text(_) => panic!("source concrete Item policy returns native integer"),
    }
}
pub fn php_minor_string(value: MinorAmount) -> String {
    match value {
        MinorAmount::Integer(value) => value.to_string(),
        MinorAmount::Text(value) => value,
    }
}
pub async fn wallet(owner: &dyn ModelOwner) -> Result<Arc<Wallet>, Error> {
    laravel::resolve::<WalletService>()
        .await
        .map_err(Error::from_framework_transport)?
        .wallet_for(owner)
        .await
}
pub async fn balance(owner: &dyn WalletOwner) -> Result<String, Error> {
    laravel::resolve::<WalletService>()
        .await
        .map_err(Error::from_framework_transport)?
        .balance(owner)
        .await
}
pub async fn balance_int(owner: &dyn WalletOwner) -> Result<i64, Error> {
    laravel::resolve::<WalletService>()
        .await
        .map_err(Error::from_framework_transport)?
        .balance_int(owner)
        .await
}
pub async fn deposit(
    owner: &dyn WalletOwner,
    amount: impl Into<MinorAmount>,
) -> Result<Arc<Transaction>, Error> {
    laravel::resolve::<WalletService>()
        .await
        .map_err(Error::from_framework_transport)?
        .deposit(owner, amount, None, true)
        .await
}
pub async fn withdraw(
    owner: &dyn WalletOwner,
    amount: impl Into<MinorAmount>,
) -> Result<Arc<Transaction>, Error> {
    laravel::resolve::<WalletService>()
        .await
        .map_err(Error::from_framework_transport)?
        .withdraw(owner, amount, None, true)
        .await
}
pub async fn transfer(
    from: WalletTarget<'_>,
    to: WalletTarget<'_>,
    amount: impl Into<MinorAmount>,
    extra: Option<jwallet::transfer::TransferExtra>,
) -> Result<Arc<Transfer>, Error> {
    laravel::resolve::<WalletService>()
        .await
        .map_err(Error::from_framework_transport)?
        .transfer(from, to, amount, extra)
        .await
}
pub async fn pay(
    customer: &dyn Customer,
    product: &dyn Product,
    force: bool,
) -> Result<Arc<Transfer>, Error> {
    laravel::resolve::<PaymentService>()
        .await
        .map_err(Error::from_framework_transport)?
        .pay(customer, product, force)
        .await
}
pub async fn safe_pay(
    customer: &dyn Customer,
    product: &dyn Product,
    force: bool,
) -> Result<Option<Arc<Transfer>>, Error> {
    laravel::resolve::<PaymentService>()
        .await
        .map_err(Error::from_framework_transport)?
        .safe_pay(customer, product, force)
        .await
}
pub async fn force_pay(
    customer: &dyn Customer,
    product: &dyn Product,
) -> Result<Arc<Transfer>, Error> {
    laravel::resolve::<PaymentService>()
        .await
        .map_err(Error::from_framework_transport)?
        .force_pay(customer, product)
        .await
}
pub async fn pay_free(
    customer: &dyn Customer,
    product: &dyn Product,
) -> Result<Arc<Transfer>, Error> {
    laravel::resolve::<PaymentService>()
        .await
        .map_err(Error::from_framework_transport)?
        .pay_free(customer, product)
        .await
}
pub async fn refund(
    customer: &dyn Customer,
    product: &dyn Product,
    force: bool,
    gifts: bool,
) -> Result<bool, Error> {
    laravel::resolve::<PaymentService>()
        .await
        .map_err(Error::from_framework_transport)?
        .refund(customer, product, force, gifts)
        .await
}
pub async fn safe_refund(
    customer: &dyn Customer,
    product: &dyn Product,
    force: bool,
    gifts: bool,
) -> Result<bool, Error> {
    laravel::resolve::<PaymentService>()
        .await
        .map_err(Error::from_framework_transport)?
        .safe_refund(customer, product, force, gifts)
        .await
}
pub async fn force_refund(
    customer: &dyn Customer,
    product: &dyn Product,
    gifts: bool,
) -> Result<bool, Error> {
    laravel::resolve::<PaymentService>()
        .await
        .map_err(Error::from_framework_transport)?
        .force_refund(customer, product, gifts)
        .await
}
pub async fn refund_gift(
    customer: &dyn Customer,
    product: &dyn Product,
    force: bool,
) -> Result<bool, Error> {
    laravel::resolve::<PaymentService>()
        .await
        .map_err(Error::from_framework_transport)?
        .refund_gift(customer, product, force)
        .await
}
pub async fn safe_refund_gift(
    customer: &dyn Customer,
    product: &dyn Product,
    force: bool,
) -> Result<bool, Error> {
    laravel::resolve::<PaymentService>()
        .await
        .map_err(Error::from_framework_transport)?
        .safe_refund_gift(customer, product, force)
        .await
}
pub async fn force_refund_gift(
    customer: &dyn Customer,
    product: &dyn Product,
) -> Result<bool, Error> {
    laravel::resolve::<PaymentService>()
        .await
        .map_err(Error::from_framework_transport)?
        .force_refund_gift(customer, product)
        .await
}
pub fn native_discount(value: jwallet::product::ScalarNumber) -> i64 {
    match value {
        jwallet::product::ScalarNumber::Integer(value) => value,
        jwallet::product::ScalarNumber::LegacyFloat(_) => {
            panic!("source concrete discount fixture returns a native integer")
        }
    }
}
pub fn scalar_number(value: jwallet::product::ScalarNumber) -> jwallet::NumberInput {
    match value {
        jwallet::product::ScalarNumber::Integer(value) => jwallet::NumberInput::Integer(value),
        jwallet::product::ScalarNumber::LegacyFloat(value) => {
            jwallet::NumberInput::LegacyFloat(value)
        }
    }
}
pub fn native_fee_float(value: jwallet::product::ScalarNumber) -> f64 {
    match value {
        jwallet::product::ScalarNumber::LegacyFloat(value) => value,
        jwallet::product::ScalarNumber::Integer(_) => {
            panic!("source concrete fee_percent has float return type")
        }
    }
}

pub async fn transactions(
    owner: &dyn WalletOwner,
) -> Result<jwallet::models::TransactionQuery, Error> {
    laravel::resolve::<WalletService>()
        .await
        .map_err(Error::from_framework_transport)?
        .transactions(owner)
        .await
}
pub async fn pay_cart(
    customer: &dyn Customer,
    cart: &dyn jwallet::cart::CartContract,
) -> Result<jwallet::payment::PaymentTransfers, Error> {
    laravel::resolve::<PaymentService>()
        .await
        .map_err(Error::from_framework_transport)?
        .pay_cart(customer, cart, false)
        .await
}
pub async fn force_pay_cart(
    customer: &dyn Customer,
    cart: &dyn jwallet::cart::CartContract,
) -> Result<jwallet::payment::PaymentTransfers, Error> {
    laravel::resolve::<PaymentService>()
        .await
        .map_err(Error::from_framework_transport)?
        .force_pay_cart(customer, cart)
        .await
}
pub async fn refund_cart(
    customer: &dyn Customer,
    cart: &dyn jwallet::cart::CartContract,
) -> Result<bool, Error> {
    laravel::resolve::<PaymentService>()
        .await
        .map_err(Error::from_framework_transport)?
        .refund_cart(customer, cart, false, false)
        .await
}
