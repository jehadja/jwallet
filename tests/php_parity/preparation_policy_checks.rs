//! SOURCE-ONLY / UNREGISTERED / UNCOMPILED real-SQL policy-consumer contracts.
//! Assumes the proposed operational preparation/consistency defaults are installed.
//! No original test is replaced. Setup/API failures are not behavioral red.
//! PHP forceTransfer calls configured transferLazy first; ONLY its default resolves
//! from/to wallets before transferExtraLazy. Atomic already materializes sender.
//! TransferRequest {from:WalletTarget,to:WalletTarget,wallets:Option<(Arc<Wallet>,Arc<Wallet>)>,
//! status,amount,extra}: ordinary transfer has None; explicit/Cart prepared inputs
//! have Some. Only context.default_transfer materializes missing wallets. The
//! seventh control observes an immediate replacement failure before recipient save.
use crate::support::{buyers::BuyerFactory, items::ItemFactory, users::UserFactory};
use jwallet::{
    Error, ErrorKind, ErrorOrigin, NumberInput,
    clock::{ClockService, SystemClock},
    identifier::{IdentifierFactory, IdentifierFactoryService, IdentifierSequence},
    models::{Transaction, TransactionType, Wallet, WalletOwner, WalletTarget},
    preparation::{
        ConsistencyPolicy, PreparationContext, PreparedTransfer, TransactionRequest,
        TransferRequest, WalletPreparation,
    },
    state::WalletKey,
    transform::TransactionDto,
    wallet::WalletService,
};
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicUsize, Ordering},
};
const SINGLE_UUID: &str = "018bcfe5-6800-7000-8000-000000000101";
const WITHDRAW_UUID: &str = "018bcfe5-6800-7000-8000-000000000102";
const DEPOSIT_UUID: &str = "018bcfe5-6800-7000-8000-000000000103";
const TRANSFER_UUID: &str = "018bcfe5-6800-7000-8000-000000000104";
#[derive(Clone, Copy, Default, PartialEq)]
enum Mode {
    #[default]
    Pass,
    TransactionFields,
    TransferFields,
    ThrowPreparation,
    DenyPotential,
    DenyCanWithdraw,
    DenyCart,
}
#[derive(Clone, Debug)]
enum Call {
    Transaction(TransactionType, String),
    Transfer,
    Positive(String),
    Potential(String, bool),
    PotentialLease(bool),
    CanWithdraw(NumberInput, NumberInput, bool),
    Transfers(Vec<(NumberInput, NumberInput)>),
}
struct Policy {
    mode: Mutex<Mode>,
    calls: Mutex<Vec<Call>>,
    thrown: Error,
    denied: Error,
}
impl Default for Policy {
    fn default() -> Self {
        Self {
            mode: Mutex::new(Mode::Pass),
            calls: Mutex::new(vec![]),
            thrown: Error::runtime("actual configured preparation failure"),
            denied: Error::from_parts(
                ErrorKind::InsufficientFunds,
                "actual policy denial",
                "16",
                ErrorOrigin::Package,
                None,
            ),
        }
    }
}
impl Policy {
    fn mode(&self) -> Mode {
        *self.mode.lock().unwrap()
    }
    fn select(&self, mode: Mode) {
        *self.mode.lock().unwrap() = mode;
        self.calls.lock().unwrap().clear();
    }
    fn push(&self, call: Call) {
        self.calls.lock().unwrap().push(call);
    }
    fn calls(&self) -> Vec<Call> {
        self.calls.lock().unwrap().clone()
    }
}
#[async_trait::async_trait]
impl WalletPreparation for Policy {
    async fn transaction(
        &self,
        context: &PreparationContext<'_>,
        request: TransactionRequest<'_>,
    ) -> Result<TransactionDto, Error> {
        self.push(Call::Transaction(request.kind, request.amount.clone()));
        if self.mode() == Mode::ThrowPreparation {
            return Err(self.thrown.clone());
        }
        let mut actual = context.default_transaction(request).await?;
        if self.mode() == Mode::TransactionFields {
            actual.confirmed = false;
            actual.meta = Some(serde_json::json!({"actual-policy":"transaction","literal":"001"}));
            actual.uuid = SINGLE_UUID.into();
        }
        Ok(actual)
    }
    async fn transfer(
        &self,
        context: &PreparationContext<'_>,
        request: TransferRequest<'_>,
    ) -> Result<PreparedTransfer, Error> {
        self.push(Call::Transfer);
        if self.mode() == Mode::ThrowPreparation {
            return Err(self.thrown.clone());
        }
        let mut actual = context.default_transfer(request).await?;
        if self.mode() == Mode::TransferFields {
            actual.withdraw.amount = "-17".into();
            actual.deposit.amount = "11".into();
            actual.withdraw.confirmed = true;
            actual.deposit.confirmed = false;
            actual.withdraw.meta = Some(serde_json::json!({"actual-leg":"withdraw"}));
            actual.deposit.meta = Some(serde_json::json!({"actual-leg":"deposit"}));
            actual.withdraw.uuid = WITHDRAW_UUID.into();
            actual.deposit.uuid = DEPOSIT_UUID.into();
            actual.uuid = Some(TRANSFER_UUID.into());
            actual.extra = Some(serde_json::json!({"actual-policy":"transfer"}));
        }
        Ok(actual)
    }
}
#[async_trait::async_trait]
impl ConsistencyPolicy for Policy {
    fn check_positive(&self, context: &PreparationContext<'_>, amount: &str) -> Result<(), Error> {
        self.push(Call::Positive(amount.into()));
        context.default_check_positive(amount)
    }
    async fn check_potential(
        &self,
        context: &PreparationContext<'_>,
        request: jwallet::preparation::PotentialRequest<'_>,
    ) -> Result<(), Error> {
        let amount = request.amount;
        let allow_zero = request.allow_zero;
        let lease_uuid = match request.actor {
            WalletTarget::Wallet(wallet) => wallet.uuid(),
            WalletTarget::Holder(owner) => owner
                .holder_ref()
                .get_cached_wallet()
                .expect("the real fixture default wallet was selected by Atomic")
                .uuid(),
        };

        self.push(Call::Potential(amount.into(), allow_zero));
        let locks = laravel::resolve::<jwallet::lock::LockService>()
            .await
            .unwrap();
        self.push(Call::PotentialLease(locks.is_blocked(&lease_uuid)));
        if self.mode() == Mode::DenyPotential {
            return Err(self.denied.clone());
        }
        context.default_check_potential_for(request).await
    }
    fn can_withdraw(
        &self,
        context: &PreparationContext<'_>,
        balance: NumberInput,
        amount: NumberInput,
        allow_zero: bool,
    ) -> Result<bool, Error> {
        self.push(Call::CanWithdraw(
            balance.clone(),
            amount.clone(),
            allow_zero,
        ));
        if self.mode() == Mode::DenyCanWithdraw {
            return Ok(false);
        }
        context.default_can_withdraw(balance, amount, allow_zero)
    }
    async fn check_transfers(
        &self,
        context: &PreparationContext<'_>,
        transfers: &[PreparedTransfer],
    ) -> Result<(), Error> {
        self.push(Call::Transfers(
            transfers
                .iter()
                .map(|t| (t.withdraw.amount.clone(), t.deposit.amount.clone()))
                .collect(),
        ));
        if self.mode() == Mode::DenyCart {
            return Err(self.thrown.clone());
        }
        context.default_check_transfers(transfers).await
    }
}

#[laravel::test(app=app)]
async fn potential_policy_observes_the_owning_wallet_lease_before_each_normal_action(
    _app: laravel::Application,
) {
    let sender = UserFactory::create().await.unwrap();
    let receiver = UserFactory::create().await.unwrap();
    sender.deposit(100).await.unwrap();
    receiver.deposit(0).await.unwrap();
    let policy = laravel::resolve::<Policy>().await.unwrap();
    let service = laravel::resolve::<WalletService>().await.unwrap();
    policy.select(Mode::Pass);
    service.withdraw(&sender, 10, None, true).await.unwrap();
    service
        .transfer(
            WalletTarget::Holder(&sender),
            WalletTarget::Holder(&receiver),
            10,
            None,
        )
        .await
        .unwrap();
    let held: Vec<_> = policy
        .calls()
        .iter()
        .filter_map(|call| match call {
            Call::PotentialLease(held) => Some(*held),
            _ => None,
        })
        .collect();
    assert_eq!(
        held,
        vec![true, true],
        "each policy check must run once while its sender lease is held"
    );
    assert_eq!(sender.balance_int().await.unwrap(), 80);
    assert_eq!(receiver.balance_int().await.unwrap(), 10);
}
#[derive(Default)]
struct CountingClock {
    count: AtomicUsize,
}
impl ClockService for CountingClock {
    fn now(&self) -> Result<laravel::time::ZonedDateTime, Error> {
        self.count.fetch_add(1, Ordering::SeqCst);
        SystemClock.now()
    }
}
struct CountingIdentifier {
    count: AtomicUsize,
    real: IdentifierFactory,
}
impl IdentifierFactoryService for CountingIdentifier {
    fn generate(&self) -> Result<String, Error> {
        self.count.fetch_add(1, Ordering::SeqCst);
        self.real.generate()
    }
}
fn app() -> laravel::Application {
    crate::support::app_builder()
        .with_services(|services| {
            services.singleton(async |_| Ok(Policy::default()));
            services.singleton_as(async |app| {
                Ok(app.resolve::<Policy>().await? as Arc<dyn WalletPreparation>)
            });
            services.singleton_as(async |app| {
                Ok(app.resolve::<Policy>().await? as Arc<dyn ConsistencyPolicy>)
            });
            services.singleton(async |_| Ok(CountingClock::default()));
            services.singleton_as(async |app| {
                Ok(app.resolve::<CountingClock>().await? as Arc<dyn ClockService>)
            });
            services.singleton(async |app| {
                Ok(CountingIdentifier {
                    count: AtomicUsize::new(0),
                    real: IdentifierFactory::new(
                        app.resolve::<dyn ClockService>().await?,
                        Arc::new(IdentifierSequence::default()),
                    ),
                })
            });
            services.singleton_as(async |app| {
                Ok(app.resolve::<CountingIdentifier>().await? as Arc<dyn IdentifierFactoryService>)
            });
        })
        .create()
}
fn failure<T>(result: Result<T, Error>) -> Error {
    match result {
        Err(actual) => actual,
        Ok(_) => panic!("actual unexpected success"),
    }
}
fn key(wallet: &Wallet) -> i64 {
    match wallet.key() {
        Some(WalletKey::Integer(id)) => id,
        other => panic!("persisted SQL key {other:?}"),
    }
}
async fn count(table: &str) -> u64 {
    laravel::db::table(jwallet::persistence::physical(table))
        .count()
        .await
        .unwrap()
}
async fn assert_raw_transaction(actual: &Transaction, amount: &str, confirmed: bool) {
    assert_eq!(actual.amount(), amount);
    assert_eq!(actual.confirmed(), confirmed);
    let rows = laravel::db::table(jwallet::persistence::physical(&actual.get_table()))
        .filter(laravel::db::col("uuid").eq(actual.uuid()))
        .filter(laravel::db::col("amount").eq(amount))
        .filter(laravel::db::col("confirmed").eq(confirmed))
        .count()
        .await
        .unwrap();
    assert_eq!(rows, 1);
    #[derive(laravel::db::FromRow)]
    struct Stored {
        meta: Option<String>,
    }
    let stored = laravel::db::table(jwallet::persistence::physical(&actual.get_table()))
        .filter(laravel::db::col("uuid").eq(actual.uuid()))
        .get::<Stored>()
        .await
        .unwrap()
        .pop()
        .unwrap();
    let metadata = stored
        .meta
        .map(|text| serde_json::from_str::<serde_json::Value>(&text).unwrap());
    assert_eq!(metadata, actual.meta());
}
async fn raw_balance(wallet: &Wallet) -> String {
    #[derive(laravel::db::FromRow)]
    struct Row {
        balance: String,
    }
    laravel::db::table(jwallet::persistence::physical(&wallet.get_table()))
        .filter(laravel::db::col("id").eq(key(wallet)))
        .get::<Row>()
        .await
        .unwrap()
        .pop()
        .unwrap()
        .balance
}
fn assert_wrapped(actual: &Error, expected: &Error) {
    assert_eq!(
        (actual.kind(), actual.origin(), actual.code()),
        (ErrorKind::TransactionFailed, ErrorOrigin::Package, "1024")
    );
    assert!(
        actual
            .previous()
            .expect("actual preparation cause")
            .same_instance(expected)
    );
}
fn number_is(actual: &NumberInput, expected: &str) {
    assert_eq!(
        jwallet::math::MathService::new(64)
            .compare(actual.clone(), expected)
            .unwrap(),
        0
    );
}

#[laravel::test(app=app)]
async fn transaction_policy_changes_actual_confirmation_metadata_and_uuid_before_persistence(
    _app: laravel::Application,
) {
    let user = UserFactory::create().await.unwrap();
    user.deposit(0).await.unwrap();
    let policy = laravel::resolve::<Policy>().await.unwrap();
    policy.select(Mode::TransactionFields);
    let actual = user.deposit(20).await.unwrap();
    assert_raw_transaction(&actual, "20", false).await;
    assert_eq!(actual.uuid(), SINGLE_UUID);
    assert_eq!(
        actual.meta(),
        Some(serde_json::json!({"actual-policy":"transaction","literal":"001"}))
    );
    assert_eq!(user.balance_int().await.unwrap(), 0);
    assert_eq!(raw_balance(&user.wallet().await.unwrap()).await, "0");
    let calls = policy.calls();
    let tx: Vec<_> = calls
        .iter()
        .filter_map(|call| match call {
            Call::Transaction(kind, amount) => Some((*kind, amount.as_str())),
            _ => None,
        })
        .collect();
    assert_eq!(tx, vec![(TransactionType::Deposit, "20")]);
    assert_eq!(count(&jwallet::persistence::transaction_table()).await, 2);
}
#[laravel::test(app=app)]
async fn transfer_policy_actual_prepared_legs_drive_rows_links_and_confirmed_balances(
    _app: laravel::Application,
) {
    let first = UserFactory::create().await.unwrap();
    let second = UserFactory::create().await.unwrap();
    first.deposit(100).await.unwrap();
    second.deposit(0).await.unwrap();
    let policy = laravel::resolve::<Policy>().await.unwrap();
    policy.select(Mode::TransferFields);
    let service = laravel::resolve::<WalletService>().await.unwrap();
    let actual = service
        .transfer(
            WalletTarget::Holder(&first),
            WalletTarget::Holder(&second),
            30,
            None,
        )
        .await
        .unwrap();
    let withdraw = actual.withdraw().await.unwrap().unwrap();
    let deposit = actual.deposit().await.unwrap().unwrap();
    assert_raw_transaction(&withdraw, "-17", true).await;
    assert_raw_transaction(&deposit, "11", false).await;
    assert_eq!(
        (withdraw.uuid(), deposit.uuid()),
        (WITHDRAW_UUID.into(), DEPOSIT_UUID.into())
    );
    assert_eq!(
        withdraw.meta(),
        Some(serde_json::json!({"actual-leg":"withdraw"}))
    );
    assert_eq!(
        deposit.meta(),
        Some(serde_json::json!({"actual-leg":"deposit"}))
    );
    assert_eq!(actual.uuid(), TRANSFER_UUID);
    assert_eq!(
        actual.extra(),
        Some(serde_json::json!({"actual-policy":"transfer"}))
    );
    assert_eq!(actual.from_key(), first.wallet().await.unwrap().key());
    assert_eq!(actual.to_key(), second.wallet().await.unwrap().key());
    assert_eq!(withdraw.wallet_key(), actual.from_key());
    assert_eq!(deposit.wallet_key(), actual.to_key());
    assert_eq!(
        (
            first.balance_int().await.unwrap(),
            second.balance_int().await.unwrap()
        ),
        (83, 0)
    );
    assert_eq!(raw_balance(&first.wallet().await.unwrap()).await, "83");
    assert_eq!(raw_balance(&second.wallet().await.unwrap()).await, "0");
    assert_eq!(
        policy
            .calls()
            .iter()
            .filter(|call| matches!(call, Call::Transfer))
            .count(),
        1
    );
    assert_eq!(count(&jwallet::persistence::transfer_table()).await, 1);
}
#[laravel::test(app=app)]
async fn preparation_throw_precedes_default_validation_identifier_and_clock_without_money_writes(
    _app: laravel::Application,
) {
    let first = UserFactory::create().await.unwrap();
    let second = UserFactory::create().await.unwrap();
    first.deposit(0).await.unwrap();
    second.deposit(0).await.unwrap();
    let policy = laravel::resolve::<Policy>().await.unwrap();
    policy.select(Mode::ThrowPreparation);
    let clock = laravel::resolve::<CountingClock>().await.unwrap();
    let ids = laravel::resolve::<CountingIdentifier>().await.unwrap();
    clock.count.store(0, Ordering::SeqCst);
    ids.count.store(0, Ordering::SeqCst);
    let actual = failure(first.deposit(-1).await);
    assert_wrapped(&actual, &policy.thrown);
    let service = laravel::resolve::<WalletService>().await.unwrap();
    let actual = failure(
        service
            .force_transfer(
                WalletTarget::Holder(&first),
                WalletTarget::Holder(&second),
                -1,
                None,
            )
            .await,
    );
    assert_wrapped(&actual, &policy.thrown);
    assert_eq!(clock.count.load(Ordering::SeqCst), 0);
    assert_eq!(ids.count.load(Ordering::SeqCst), 0);
    assert!(
        !policy
            .calls()
            .iter()
            .any(|call| matches!(call, Call::Positive(_)))
    );
    assert_eq!(count(&jwallet::persistence::transaction_table()).await, 2);
    assert_eq!(count(&jwallet::persistence::transfer_table()).await, 0);
    assert_eq!(
        (
            first.balance_int().await.unwrap(),
            second.balance_int().await.unwrap()
        ),
        (0, 0)
    );
}
#[laravel::test(app=app)]
async fn potential_policy_is_once_per_normal_action_safe_absorbs_and_force_bypasses_it(
    _app: laravel::Application,
) {
    let first = UserFactory::create().await.unwrap();
    let second = UserFactory::create().await.unwrap();
    first.deposit(100).await.unwrap();
    second.deposit(0).await.unwrap();
    let policy = laravel::resolve::<Policy>().await.unwrap();
    policy.select(Mode::DenyPotential);
    let service = laravel::resolve::<WalletService>().await.unwrap();
    assert!(failure(first.withdraw(10).await).same_instance(&policy.denied));
    assert!(
        failure(
            service
                .transfer(
                    WalletTarget::Holder(&first),
                    WalletTarget::Holder(&second),
                    10,
                    None
                )
                .await
        )
        .same_instance(&policy.denied)
    );
    assert!(
        service
            .safe_transfer(
                WalletTarget::Holder(&first),
                WalletTarget::Holder(&second),
                10,
                None
            )
            .await
            .unwrap()
            .is_none()
    );
    assert_eq!(count(&jwallet::persistence::transaction_table()).await, 2);
    service
        .force_withdraw(&first, 10, None, true)
        .await
        .unwrap();
    service
        .force_transfer(
            WalletTarget::Holder(&first),
            WalletTarget::Holder(&second),
            10,
            None,
        )
        .await
        .unwrap();
    assert_eq!(
        (
            first.balance_int().await.unwrap(),
            second.balance_int().await.unwrap()
        ),
        (80, 10)
    );
    let calls = policy.calls();
    let checks: Vec<_> = calls
        .iter()
        .filter_map(|call| match call {
            Call::Potential(amount, allow) => Some((amount.as_str(), *allow)),
            _ => None,
        })
        .collect();
    assert_eq!(checks, vec![("10", false), ("10", false), ("10", false)]);
    let positive: Vec<_> = calls
        .iter()
        .filter_map(|call| match call {
            Call::Positive(amount) => Some(amount),
            _ => None,
        })
        .collect();
    assert_eq!(positive.len(), 3);
    for amount in positive {
        number_is(&NumberInput::Text(amount.clone()), "10");
    }
}
#[laravel::test(app=app)]
async fn can_withdraw_policy_is_consumed_by_query_and_default_potential_after_empty_precedence(
    _app: laravel::Application,
) {
    let funded = UserFactory::create().await.unwrap();
    let empty = UserFactory::create().await.unwrap();
    funded.deposit(100).await.unwrap();
    empty.deposit(0).await.unwrap();
    let policy = laravel::resolve::<Policy>().await.unwrap();
    policy.select(Mode::DenyCanWithdraw);
    let service = laravel::resolve::<WalletService>().await.unwrap();
    assert!(!service.can_withdraw(&funded, 10, false).await.unwrap());
    assert_eq!(
        failure(funded.withdraw(10).await).kind(),
        ErrorKind::InsufficientFunds
    );
    assert_eq!(
        failure(empty.withdraw(1).await).kind(),
        ErrorKind::BalanceIsEmpty
    );
    let calls = policy.calls();
    let checks: Vec<_> = calls
        .iter()
        .filter_map(|call| match call {
            Call::CanWithdraw(balance, amount, allow) => Some((balance, amount, *allow)),
            _ => None,
        })
        .collect();
    assert_eq!(checks.len(), 2);
    for (balance, amount, allow) in checks {
        number_is(balance, "100");
        number_is(amount, "10");
        assert!(!allow);
    }
    assert_eq!(count(&jwallet::persistence::transaction_table()).await, 2);
    assert_eq!(funded.balance_int().await.unwrap(), 100);
}
#[laravel::test(app=app)]
async fn cart_aggregate_policy_sees_all_prepared_legs_and_can_reject_before_any_money_write(
    _app: laravel::Application,
) {
    let buyer = BuyerFactory::create().await.unwrap();
    buyer.deposit(100).await.unwrap();
    let first = ItemFactory::create("first policy product", 10, 10)
        .await
        .unwrap();
    let second = ItemFactory::create("second policy product", 20, 10)
        .await
        .unwrap();
    let cast = laravel::resolve::<dyn jwallet::cast::WalletCast>()
        .await
        .unwrap();
    let first_wallet = cast
        .get_wallet(WalletTarget::Holder(&first), true)
        .await
        .unwrap();
    let second_wallet = cast
        .get_wallet(WalletTarget::Holder(&second), true)
        .await
        .unwrap();
    let math = laravel::resolve::<dyn jwallet::math::MathOperations>()
        .await
        .unwrap();
    let cart = jwallet::cart::Cart::new(cast.into(), math.into())
        .with_items(vec![&first, &second])
        .unwrap();
    let policy = laravel::resolve::<Policy>().await.unwrap();
    policy.select(Mode::DenyCart);
    let actual = failure(
        laravel::resolve::<jwallet::payment::PaymentService>()
            .await
            .unwrap()
            .pay_cart(&buyer, &cart, false)
            .await,
    );
    assert_wrapped(&actual, &policy.thrown);
    let calls = policy.calls();
    let aggregates: Vec<_> = calls
        .iter()
        .filter_map(|call| match call {
            Call::Transfers(actual) => Some(actual),
            _ => None,
        })
        .collect();
    assert_eq!(aggregates.len(), 1);
    assert_eq!(aggregates[0].len(), 2);
    // The pinned Item price adds the actual customer's holder key.
    for ((withdraw, deposit), price) in aggregates[0].iter().zip([10, 20]) {
        let amount = (price + buyer.key()).to_string();
        number_is(withdraw, &format!("-{amount}"));
        number_is(deposit, &amount);
    }
    assert_eq!(buyer.balance_int().await.unwrap(), 100);
    assert_eq!(count(&jwallet::persistence::transaction_table()).await, 1);
    assert_eq!(count(&jwallet::persistence::transfer_table()).await, 0);
    let purchase = laravel::resolve::<jwallet::models::Purchase>()
        .await
        .unwrap();
    assert_eq!(count(&purchase.get_table()).await, 0);
    assert_ne!(key(&first_wallet), key(&second_wallet));
}

#[laravel::test(app=app)]
async fn replacement_transfer_throw_precedes_lazy_recipient_wallet_creation(
    _app: laravel::Application,
) {
    let sender = UserFactory::create().await.unwrap();
    let receiver = UserFactory::create().await.unwrap();
    sender.deposit(0).await.unwrap();
    assert_eq!(count(&jwallet::persistence::wallet_table()).await, 1);
    assert!(
        WalletOwner::holder_ref(&receiver)
            .get_cached_wallet()
            .is_none()
    );
    let policy = laravel::resolve::<Policy>().await.unwrap();
    policy.select(Mode::ThrowPreparation);
    let actual = failure(
        laravel::resolve::<WalletService>()
            .await
            .unwrap()
            .force_transfer(
                WalletTarget::Holder(&sender),
                WalletTarget::Holder(&receiver),
                1,
                None,
            )
            .await,
    );
    assert_wrapped(&actual, &policy.thrown);
    assert_eq!(
        policy
            .calls()
            .iter()
            .filter(|call| matches!(call, Call::Transfer))
            .count(),
        1
    );
    assert_eq!(count(&jwallet::persistence::wallet_table()).await, 1);
    assert!(
        WalletOwner::holder_ref(&receiver)
            .get_cached_wallet()
            .is_none()
    );
    assert_eq!(count(&jwallet::persistence::transaction_table()).await, 1);
    assert_eq!(count(&jwallet::persistence::transfer_table()).await, 0);
    assert_eq!(sender.balance_int().await.unwrap(), 0);
}
