//! Translation hooks must change actual financial errors without changing their effects.
use crate::support::{buyers::BuyerFactory, items::ItemFactory, users::UserFactory};
use jwallet::{
    Error, ErrorKind,
    payment::PaymentService,
    translation::{CatalogTranslator, LocaleConfig, Translator},
};
use std::sync::{Arc, Mutex};

#[derive(Default)]
struct RecordingTranslator {
    keys: Mutex<Vec<String>>,
    failure: Mutex<Option<Error>>,
}
impl Translator for RecordingTranslator {
    fn get(&self, key: &str) -> Result<String, Error> {
        self.keys.lock().unwrap().push(key.to_owned());
        if let Some(failure) = self.failure.lock().unwrap().clone() {
            return Err(failure);
        }
        Ok(format!("translated({key})"))
    }
}
fn configured_app() -> laravel::Application {
    crate::support::app_builder()
        .with_services(|services| {
            services.singleton(async |_| Ok(RecordingTranslator::default()));
            services.singleton_as(async |app| {
                Ok(app.resolve::<RecordingTranslator>().await? as Arc<dyn Translator>)
            });
        })
        .create()
}
fn failure<T>(value: Result<T, Error>) -> Error {
    match value {
        Err(error) => error,
        Ok(_) => panic!("actual operation unexpectedly succeeded"),
    }
}
async fn ledger_rows() -> u64 {
    laravel::db::table(jwallet::persistence::physical(
        &jwallet::persistence::transaction_table(),
    ))
    .count()
    .await
    .unwrap()
}
fn assert_message(error: &Error, kind: ErrorKind, code: &str, key: &str) {
    assert_eq!(error.kind(), kind);
    assert_eq!(error.code(), code);
    assert_eq!(error.message(), format!("translated(wallet::errors.{key})"));
}
#[laravel::test(app=configured_app)]
async fn custom_insufficient_funds_message_comes_from_actual_key_and_keeps_sql_unchanged(
    _app: laravel::Application,
) {
    let user = UserFactory::create().await.unwrap();
    user.deposit(1).await.unwrap();
    let translator = laravel::resolve::<RecordingTranslator>().await.unwrap();
    assert!(translator.keys.lock().unwrap().is_empty());
    let error = failure(user.withdraw(2).await);
    assert_message(
        &error,
        ErrorKind::InsufficientFunds,
        "16",
        "insufficient_funds",
    );
    assert_eq!(
        *translator.keys.lock().unwrap(),
        vec!["wallet::errors.insufficient_funds"]
    );
    assert_eq!(user.balance_int().await.unwrap(), 1);
    assert_eq!(ledger_rows().await, 1);
}
#[laravel::test(app=configured_app)]
async fn positive_and_empty_errors_keep_separate_translated_keys_and_codes(
    _app: laravel::Application,
) {
    let user = UserFactory::create().await.unwrap();
    assert_message(
        &failure(user.deposit(-1).await),
        ErrorKind::AmountInvalid,
        "1",
        "price_positive",
    );
    assert_message(
        &failure(user.withdraw(1).await),
        ErrorKind::BalanceIsEmpty,
        "2",
        "wallet_empty",
    );
    assert_eq!(
        *laravel::resolve::<RecordingTranslator>()
            .await
            .unwrap()
            .keys
            .lock()
            .unwrap(),
        vec![
            "wallet::errors.price_positive",
            "wallet::errors.wallet_empty"
        ]
    );
    assert_eq!(user.balance_int().await.unwrap(), 0);
    assert_eq!(ledger_rows().await, 0);
}
#[laravel::test(app=configured_app)]
async fn confirmation_validation_uses_all_three_source_translation_keys(
    _app: laravel::Application,
) {
    let user = UserFactory::create().await.unwrap();
    let transaction = user.deposit(10).await.unwrap();
    let wallet = user.wallet().await.unwrap();
    assert_message(
        &failure(wallet.confirm(&transaction).await),
        ErrorKind::ConfirmedInvalid,
        "4",
        "confirmed_invalid",
    );
    assert!(wallet.reset_confirm(&transaction).await.unwrap());
    assert_message(
        &failure(wallet.reset_confirm(&transaction).await),
        ErrorKind::UnconfirmedInvalid,
        "8",
        "unconfirmed_invalid",
    );
    let other = UserFactory::create().await.unwrap();
    assert_message(
        &failure(
            other
                .wallet()
                .await
                .unwrap()
                .force_confirm(&transaction)
                .await,
        ),
        ErrorKind::WalletOwnerInvalid,
        "64",
        "owner_invalid",
    );
    assert!(!transaction.confirmed());
    assert_eq!(user.balance_int().await.unwrap(), 0);
    assert_eq!(ledger_rows().await, 1);
}
#[laravel::test(app=configured_app)]
async fn stock_error_is_translated_before_any_money_is_written(_app: laravel::Application) {
    let buyer = BuyerFactory::create().await.unwrap();
    buyer.deposit(100).await.unwrap();
    let product = ItemFactory::create("no stock", 10, 0).await.unwrap();
    let error = failure(
        laravel::resolve::<PaymentService>()
            .await
            .unwrap()
            .pay(&buyer, &product, false)
            .await,
    );
    assert_message(&error, ErrorKind::ProductEnded, "32", "product_stock");
    assert_eq!(buyer.balance_int().await.unwrap(), 100);
    assert_eq!(ledger_rows().await, 1);
}
#[laravel::test(app=configured_app)]
async fn external_translator_failure_wraps_for_normal_payment_and_safe_payment_returns_none(
    _app: laravel::Application,
) {
    let buyer = BuyerFactory::create().await.unwrap();
    buyer.deposit(1).await.unwrap();
    let product = ItemFactory::create("unaffordable", 10, 3).await.unwrap();
    let expected = Error::exception("actual host translator failure");
    *laravel::resolve::<RecordingTranslator>()
        .await
        .unwrap()
        .failure
        .lock()
        .unwrap() = Some(expected.clone());
    let payment = laravel::resolve::<PaymentService>().await.unwrap();
    let error = failure(payment.pay(&buyer, &product, false).await);
    assert_eq!(error.kind(), ErrorKind::TransactionFailed);
    assert_eq!(error.code(), "1024");
    assert_eq!(
        error.message(),
        "Transaction failed. Message: actual host translator failure"
    );
    assert!(error.previous().unwrap().same_instance(&expected));
    assert!(
        payment
            .safe_pay(&buyer, &product, false)
            .await
            .unwrap()
            .is_none()
    );
    assert_eq!(buyer.balance_int().await.unwrap(), 1);
    assert_eq!(ledger_rows().await, 1);
}
#[laravel::test(app=crate::support::create_app)]
async fn locale_changed_after_service_resolution_changes_real_wallet_validation(
    _app: laravel::Application,
) {
    let user = UserFactory::create().await.unwrap();
    user.deposit(1).await.unwrap();
    let locale = laravel::resolve::<LocaleConfig>().await.unwrap();
    locale.set_locale("es");
    let error = failure(user.withdraw(2).await);
    assert_eq!(
        (error.kind(), error.code(), error.message()),
        (ErrorKind::InsufficientFunds, "16", "Fondos Insuficientes")
    );
    assert_eq!(user.balance_int().await.unwrap(), 1);
    assert_eq!(ledger_rows().await, 1);
}
#[laravel::test(app=crate::support::create_app)]
async fn catalog_is_operational_and_missing_keys_and_locale_fallback_are_explicit(
    _app: laravel::Application,
) {
    let locale = laravel::resolve::<LocaleConfig>().await.unwrap();
    let translator = laravel::resolve::<CatalogTranslator>().await.unwrap();
    assert_eq!(
        translator.get("wallet::errors.wallet_empty").unwrap(),
        "Wallet is empty"
    );
    locale.set_locale("es");
    assert_eq!(
        translator.get("wallet::errors.insufficient_funds").unwrap(),
        "Fondos Insuficientes"
    );
    locale.set_locale("unavailable-locale");
    assert_eq!(
        translator.get("wallet::errors.wallet_empty").unwrap(),
        "Wallet is empty"
    );
    assert_eq!(
        translator.get("wallet::errors.missing-key").unwrap(),
        "wallet::errors.missing-key"
    );
    assert_eq!(
        translator.get("application.missing-key").unwrap(),
        "application.missing-key"
    );
}
