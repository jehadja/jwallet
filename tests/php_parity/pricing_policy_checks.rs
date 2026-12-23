//! UNREGISTERED SOURCE DRAFT: no execution or pricing feature credit.
//! Proposed object-safe async traits mirror existing concrete public arguments:
//! DiscountPolicy::get_discount(WalletTarget<'_>, WalletTarget<'_>) -> Result<i64,Error>
//! TaxPolicy::get_fee(WalletTarget<'_>, NumberInput) -> Result<String,Error>.
//! First establish operational default-forwarding traits before meaningful reds;
//! missing imports/APIs are setup failures. Existing product-facet tests stay intact.
use crate::support::{buyers::BuyerFactory, items::ItemFactory};
use jwallet::{
    Error, ErrorKind, NumberInput,
    gift::GiftService,
    models::{Transfer, Wallet, WalletTarget},
    pricing::{DiscountPolicy, TaxPolicy},
};
use std::sync::{Arc, Mutex};
#[derive(Default)]
struct Policy {
    calls: Mutex<Vec<&'static str>>,
    tax_inputs: Mutex<Vec<NumberInput>>,
    failure: Mutex<Option<Error>>,
}
#[async_trait::async_trait]
impl DiscountPolicy for Policy {
    async fn get_discount(
        &self,
        _from: WalletTarget<'_>,
        _to: WalletTarget<'_>,
    ) -> Result<i64, Error> {
        self.calls.lock().unwrap().push("discount");
        Ok(2)
    }
}
#[async_trait::async_trait]
impl TaxPolicy for Policy {
    async fn get_fee(&self, _to: WalletTarget<'_>, amount: NumberInput) -> Result<String, Error> {
        self.calls.lock().unwrap().push("tax");
        self.tax_inputs.lock().unwrap().push(amount);
        if let Some(actual) = self.failure.lock().unwrap().clone() {
            return Err(actual);
        }
        Ok("3".to_owned())
    }
}
fn app() -> laravel::Application {
    crate::support::app_builder()
        .with_services(|services| {
            services.singleton(async |_| Ok(Policy::default()));
            services.singleton_as(async |app| {
                Ok(app.resolve::<Policy>().await? as Arc<dyn DiscountPolicy>)
            });
            services
                .singleton_as(async |app| Ok(app.resolve::<Policy>().await? as Arc<dyn TaxPolicy>));
            // Pin this independent conversion input to the package's actual identity
            // converter; these controls exercise policy consumption, not FX-rate logic.
            services.singleton_as(async |_| {
                Ok(Arc::new(jwallet::exchange::ExchangeService)
                    as Arc<dyn jwallet::exchange::ExchangeConverter>)
            });
        })
        .create()
}
async fn raw_amounts() -> Vec<String> {
    #[derive(laravel::db::FromRow)]
    struct Row {
        amount: String,
    }
    laravel::db::table(jwallet::persistence::physical(
        &jwallet::persistence::transaction_table(),
    ))
    .order_by(laravel::db::col("id").asc())
    .get::<Row>()
    .await
    .unwrap()
    .into_iter()
    .map(|row| row.amount)
    .collect()
}
async fn failure<T>(operation: impl std::future::Future<Output = Result<T, Error>>) -> Error {
    match operation.await {
        Err(actual) => actual,
        Ok(_) => panic!("actual operation unexpectedly succeeded"),
    }
}
async fn transfer_count() -> u64 {
    laravel::db::table(jwallet::persistence::physical(
        &jwallet::persistence::transfer_table(),
    ))
    .count()
    .await
    .unwrap()
}
async fn assert_legs(transfer: &Transfer, withdraw: &str, deposit: &str) {
    assert_eq!(
        transfer.withdraw().await.unwrap().unwrap().amount(),
        withdraw
    );
    assert_eq!(transfer.deposit().await.unwrap().unwrap().amount(), deposit);
}
fn assert_fee_input(policy: &Policy, expected: &str) {
    let actual = policy.tax_inputs.lock().unwrap().clone();
    assert_eq!(actual.len(), 1);
    // Keep the actual NumberInput unchanged in the spy. Numeric comparison checks
    // the source amount without inventing a scale/lexical contract for the host hook.
    assert_eq!(
        jwallet::math::MathService::new(64)
            .compare(actual[0].clone(), expected)
            .unwrap(),
        0
    );
}
async fn sql_balance(wallet: &Wallet) -> String {
    #[derive(laravel::db::FromRow)]
    struct Row {
        balance: String,
    }
    let key = match wallet.key() {
        Some(jwallet::state::WalletKey::Integer(key)) => key,
        other => panic!("expected persisted SQL wallet key: {other:?}"),
    };
    laravel::db::table(jwallet::persistence::physical(&wallet.get_table()))
        .filter(laravel::db::col("id").eq(key))
        .get::<Row>()
        .await
        .unwrap()
        .pop()
        .unwrap()
        .balance
}
async fn product_wallet(product: &crate::support::items::Item) -> Arc<Wallet> {
    laravel::resolve::<dyn jwallet::cast::WalletCast>()
        .await
        .unwrap()
        .get_wallet(WalletTarget::Holder(product), true)
        .await
        .unwrap()
}

#[laravel::test(app=app)]
async fn transfer_consumes_configured_discount_and_fee_in_source_order(_app: laravel::Application) {
    let buyer = BuyerFactory::create().await.unwrap();
    let recipient = BuyerFactory::create().await.unwrap();
    buyer.deposit(100).await.unwrap();
    let transfer = buyer.transfer(&recipient, 30).await.unwrap();
    assert_legs(&transfer, "-31", "28").await; // max(30-2,0)+3 / max(30-2,0)
    assert_eq!(buyer.balance_int().await.unwrap(), 69);
    assert_eq!(recipient.balance_int().await.unwrap(), 28);
    assert_eq!(sql_balance(&buyer.wallet().await.unwrap()).await, "69");
    assert_eq!(sql_balance(&recipient.wallet().await.unwrap()).await, "28");
    assert_eq!(raw_amounts().await, ["100", "-31", "28"]);
    let policy = laravel::resolve::<Policy>().await.unwrap();
    assert_eq!(*policy.calls.lock().unwrap(), ["discount", "tax"]);
    assert_fee_input(&policy, "30"); // ordinary transfer fee uses ORIGINAL amount
}
#[laravel::test(app=app)]
async fn gift_consumes_configured_fee_after_discount_and_keeps_recipient_separate(
    _app: laravel::Application,
) {
    let buyer = BuyerFactory::create().await.unwrap();
    assert_eq!(buyer.record.id, 1);
    let recipient = BuyerFactory::create().await.unwrap();
    let product = ItemFactory::create("gift policy", 29, 3).await.unwrap(); // actual price29+buyer1=30
    buyer.deposit(100).await.unwrap();
    let transfer = laravel::resolve::<GiftService>()
        .await
        .unwrap()
        .gift(&buyer, WalletTarget::Holder(&recipient), &product, false)
        .await
        .unwrap();
    assert_legs(&transfer, "-31", "28").await;
    assert_eq!(buyer.balance_int().await.unwrap(), 69);
    assert_eq!(
        product_wallet(&product).await.balance_int().await.unwrap(),
        28
    );
    assert_eq!(sql_balance(&buyer.wallet().await.unwrap()).await, "69");
    assert_eq!(
        sql_balance(product_wallet(&product).await.as_ref()).await,
        "28"
    );
    assert_eq!(recipient.balance_int().await.unwrap(), 0); // owner of gift, not financial recipient
    assert_eq!(
        transfer.from_wallet().await.unwrap().unwrap().key(),
        recipient.wallet().await.unwrap().key()
    );
    assert_eq!(raw_amounts().await, ["100", "-31", "28"]);
    let policy = laravel::resolve::<Policy>().await.unwrap();
    assert_eq!(*policy.calls.lock().unwrap(), ["discount", "tax"]);
    assert_fee_input(&policy, "28"); // HasGift taxes POST-discount amount
}
#[laravel::test(app=app)]
async fn exchange_consumes_only_configured_fee_with_actual_identity_rate(
    _app: laravel::Application,
) {
    let buyer = BuyerFactory::create().await.unwrap();
    let recipient = BuyerFactory::create().await.unwrap();
    buyer.deposit(100).await.unwrap();
    let transfer = buyer
        .wallet()
        .await
        .unwrap()
        .exchange(WalletTarget::Holder(&recipient), 30, None)
        .await
        .unwrap();
    assert_legs(&transfer, "-33", "30").await;
    assert_eq!(buyer.balance_int().await.unwrap(), 67);
    assert_eq!(recipient.balance_int().await.unwrap(), 30);
    assert_eq!(sql_balance(&buyer.wallet().await.unwrap()).await, "67");
    assert_eq!(sql_balance(&recipient.wallet().await.unwrap()).await, "30");
    assert_eq!(raw_amounts().await, ["100", "-33", "30"]);
    let policy = laravel::resolve::<Policy>().await.unwrap();
    assert_eq!(*policy.calls.lock().unwrap(), ["tax"]); // no discount on CanExchange path
    assert_fee_input(&policy, "30");
}
#[laravel::test(app=app)]
async fn actual_tax_failure_precedes_financial_writes_on_all_three_routes(
    _app: laravel::Application,
) {
    let buyer = BuyerFactory::create().await.unwrap();
    let recipient = BuyerFactory::create().await.unwrap();
    let product = ItemFactory::create("failing policy", 29, 3).await.unwrap();
    buyer.deposit(100).await.unwrap();
    let expected = Error::runtime("actual configured tax failure");
    let policy = laravel::resolve::<Policy>().await.unwrap();
    *policy.failure.lock().unwrap() = Some(expected.clone());
    let a = failure(buyer.transfer(&recipient, 30)).await;
    let gift = laravel::resolve::<GiftService>().await.unwrap();
    let b = failure(gift.gift(&buyer, WalletTarget::Holder(&recipient), &product, false)).await;
    let sender = buyer.wallet().await.unwrap();
    let c = failure(sender.exchange(WalletTarget::Holder(&recipient), 30, None)).await;
    for actual in [a, b, c] {
        assert_eq!(
            (actual.kind(), actual.code()),
            (ErrorKind::TransactionFailed, "1024")
        );
        assert!(actual.previous().unwrap().same_instance(&expected));
    }
    assert_eq!(
        *policy.calls.lock().unwrap(),
        ["discount", "tax", "discount", "tax", "tax"]
    );
    assert_eq!(buyer.balance_int().await.unwrap(), 100);
    assert_eq!(sql_balance(&buyer.wallet().await.unwrap()).await, "100");
    assert_eq!(recipient.balance_int().await.unwrap(), 0);
    assert_eq!(
        product_wallet(&product).await.balance_int().await.unwrap(),
        0
    );
    assert_eq!(raw_amounts().await, ["100"]);
    assert_eq!(transfer_count().await, 0);
}
