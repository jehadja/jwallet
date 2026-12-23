//! Core money operations through the real Laravel SQL host.
//! Supplemental contracts from pinned WalletTest/HasWallet; originals stay unchanged.
use crate::support::users::UserFactory;
use jwallet::{Error, ErrorKind, config::WalletTables, models::Transaction, state::WalletKey};
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};

fn integer_key(key: Option<WalletKey>) -> i64 {
    match key {
        Some(WalletKey::Integer(key)) => key,
        other => panic!("expected the persisted SQL integer key, got {other:?}"),
    }
}

async fn assert_transaction_row(
    transaction: &Transaction,
    amount: &str,
    confirmed: bool,
    kind: &str,
) {
    let tables = laravel::resolve::<WalletTables>().await.unwrap();
    assert_eq!(transaction.amount(), amount);
    assert_eq!(transaction.confirmed(), confirmed);
    assert_eq!(
        laravel::db::table(tables.physical(&tables.transaction))
            .filter(laravel::db::col("id").eq(integer_key(transaction.key())))
            .filter(laravel::db::col("wallet_id").eq(integer_key(transaction.wallet_key())))
            .filter(laravel::db::col("uuid").eq(transaction.uuid()))
            .filter(laravel::db::col("amount").eq(amount))
            .filter(laravel::db::col("confirmed").eq(confirmed))
            .filter(laravel::db::col("type").eq(kind))
            .count()
            .await
            .unwrap(),
        1,
        "the returned transaction must describe the actual persisted row"
    );
}

async fn assert_persisted_balance(balance: &str) {
    let tables = laravel::resolve::<WalletTables>().await.unwrap();
    assert_eq!(
        laravel::db::table(tables.physical(&tables.wallet))
            .filter(laravel::db::col("balance").eq(balance))
            .count()
            .await
            .unwrap(),
        1
    );
}

fn failure<T>(result: Result<T, Error>) -> Error {
    match result {
        Err(error) => error,
        Ok(_) => panic!("the operation unexpectedly succeeded"),
    }
}

#[laravel::test(app = crate::support::create_app)]
async fn sql_host_and_user_factory_are_operational(_app: laravel::Application) {
    let user = UserFactory::create().await.unwrap();
    let tables = laravel::resolve::<WalletTables>().await.unwrap();
    assert!(user.key() > 0);
    assert_eq!(laravel::db::table("testsusers").count().await.unwrap(), 1);
    assert_eq!(
        laravel::db::table(tables.physical(&tables.wallet))
            .count()
            .await
            .unwrap(),
        0
    );
    assert_eq!(
        laravel::db::table(tables.physical(&tables.transaction))
            .count()
            .await
            .unwrap(),
        0
    );
}

#[laravel::test(app = crate::support::create_app)]
async fn reading_default_balance_does_not_persist_the_pending_wallet(_app: laravel::Application) {
    let user = UserFactory::create().await.unwrap();
    let tables = laravel::resolve::<WalletTables>().await.unwrap();
    assert_eq!(user.balance_int().await.unwrap(), 0);
    let pending = user.wallet().await.unwrap();
    assert!(!pending.exists());
    assert_eq!(pending.key(), None);
    assert_eq!(
        laravel::db::table(tables.physical(&tables.wallet))
            .count()
            .await
            .unwrap(),
        0
    );
    user.deposit(10).await.unwrap();
    assert_eq!(user.balance_int().await.unwrap(), 10);
    assert!(user.wallet().await.unwrap().exists());
    assert_eq!(
        laravel::db::table(tables.physical(&tables.wallet))
            .count()
            .await
            .unwrap(),
        1
    );
    assert_persisted_balance("10").await;
}

#[laravel::test(app = crate::support::create_app)]
async fn confirmed_deposit_persists_amount_metadata_and_configured_record(
    _app: laravel::Application,
) {
    let user = UserFactory::create().await.unwrap();
    let metadata = serde_json::json!({"reference": "invoice-17", "nested": [false, null, "001"]});
    let transaction = user
        .deposit_with_options(17, Some(metadata.clone()), true)
        .await
        .unwrap();
    assert_transaction_row(&transaction, "17", true, "deposit").await;
    assert_eq!(transaction.meta(), Some(metadata));
    assert!(
        transaction
            .record::<crate::support::models::TestTransaction>()
            .is_some()
    );
    assert!(
        user.wallet()
            .await
            .unwrap()
            .record::<crate::support::models::TestWallet>()
            .is_some()
    );
    assert_eq!(user.balance_int().await.unwrap(), 17);
    assert_persisted_balance("17").await;
}

#[laravel::test(app = crate::support::create_app)]
async fn unconfirmed_rows_do_not_change_the_confirmed_balance(_app: laravel::Application) {
    let user = UserFactory::create().await.unwrap();
    let deposit = user.deposit_with_options(100, None, false).await.unwrap();
    assert_transaction_row(&deposit, "100", false, "deposit").await;
    assert_eq!(user.balance_int().await.unwrap(), 0);
    assert_persisted_balance("0").await;
    user.deposit(20).await.unwrap();
    let withdraw = user.withdraw_with_options(7, None, false).await.unwrap();
    assert_transaction_row(&withdraw, "-7", false, "withdraw").await;
    assert_eq!(user.balance_int().await.unwrap(), 20);
    assert_persisted_balance("20").await;
    let tables = laravel::resolve::<WalletTables>().await.unwrap();
    assert_eq!(
        laravel::db::table(tables.physical(&tables.transaction))
            .count()
            .await
            .unwrap(),
        3
    );
}

#[laravel::test(app = crate::support::create_app)]
async fn confirmed_withdrawal_persists_a_negative_amount_and_reduces_balance(
    _app: laravel::Application,
) {
    let user = UserFactory::create().await.unwrap();
    user.deposit(100).await.unwrap();
    let metadata = serde_json::json!({"purpose": "order"});
    let transaction = user
        .withdraw_with_options(30, Some(metadata.clone()), true)
        .await
        .unwrap();
    assert_transaction_row(&transaction, "-30", true, "withdraw").await;
    assert_eq!(transaction.meta(), Some(metadata));
    assert_eq!(user.balance_int().await.unwrap(), 70);
    assert_persisted_balance("70").await;
}

#[laravel::test(app = crate::support::create_app)]
async fn invalid_and_unfunded_operations_preserve_rows_and_validation_order(
    _app: laravel::Application,
) {
    let user = UserFactory::create().await.unwrap();
    let invalid = failure(user.deposit(-1).await);
    assert_eq!(
        (invalid.kind(), invalid.code()),
        (ErrorKind::AmountInvalid, "1")
    );
    let empty = failure(user.withdraw(-1).await);
    assert_eq!(
        (empty.kind(), empty.code()),
        (ErrorKind::BalanceIsEmpty, "2")
    );
    user.deposit(10).await.unwrap();
    let invalid = failure(user.withdraw(-1).await);
    assert_eq!(
        (invalid.kind(), invalid.code()),
        (ErrorKind::AmountInvalid, "1")
    );
    let insufficient = failure(user.withdraw(11).await);
    assert_eq!(
        (insufficient.kind(), insufficient.code()),
        (ErrorKind::InsufficientFunds, "16")
    );
    assert_eq!(user.balance_int().await.unwrap(), 10);
    assert_persisted_balance("10").await;
    let tables = laravel::resolve::<WalletTables>().await.unwrap();
    assert_eq!(
        laravel::db::table(tables.physical(&tables.transaction))
            .count()
            .await
            .unwrap(),
        1
    );
}

#[laravel::test(app = crate::support::create_app)]
async fn zero_deposit_and_zero_withdrawal_are_valid_transactions(_app: laravel::Application) {
    let user = UserFactory::create().await.unwrap();
    let deposit = user.deposit(0).await.unwrap();
    assert_transaction_row(&deposit, "0", true, "deposit").await;
    let withdraw = user.withdraw(0).await.unwrap();
    assert_transaction_row(&withdraw, "0", true, "withdraw").await;
    assert_ne!(deposit.key(), withdraw.key());
    assert_eq!(user.balance_int().await.unwrap(), 0);
    let tables = laravel::resolve::<WalletTables>().await.unwrap();
    assert_eq!(
        laravel::db::table(tables.physical(&tables.transaction))
            .count()
            .await
            .unwrap(),
        2
    );
}

#[laravel::test(app = crate::support::create_app)]
async fn exact_amounts_beyond_machine_integer_range_roundtrip_through_sql(
    _app: laravel::Application,
) {
    let user = UserFactory::create().await.unwrap();
    let amount = "100000000000000000000000000000000000001";
    let deposit = user.deposit(amount).await.unwrap();
    assert_transaction_row(&deposit, amount, true, "deposit").await;
    assert_persisted_balance(amount).await;
    let withdraw = user.withdraw(amount).await.unwrap();
    assert_transaction_row(
        &withdraw,
        "-100000000000000000000000000000000000001",
        true,
        "withdraw",
    )
    .await;
    assert_eq!(user.balance_int().await.unwrap(), 0);
    assert_persisted_balance("0").await;
}

struct FixedClock {
    calls: Arc<AtomicUsize>,
}

impl jwallet::clock::ClockService for FixedClock {
    fn now(&self) -> Result<laravel::time::ZonedDateTime, Error> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        Ok("2023-11-14T22:13:20.123+00:00[UTC]".parse().unwrap())
    }
}

fn uuid_bytes(actual: &str) -> [u8; 16] {
    assert_eq!(actual.len(), 36);
    let mut bytes = [0; 16];
    let mut position = 0;
    for (index, byte) in actual.bytes().enumerate() {
        if [8, 13, 18, 23].contains(&index) {
            assert_eq!(byte, b'-');
            continue;
        }
        let digit = match byte {
            b'0'..=b'9' => byte - b'0',
            b'a'..=b'f' => byte - b'a' + 10,
            _ => panic!("expected a canonical lowercase UUID, got {actual}"),
        };
        bytes[position / 2] = (bytes[position / 2] << 4) | digit;
        position += 1;
    }
    bytes
}

#[test]
fn identifier_uses_the_injected_clock_for_uuid_v7_timestamp() {
    use jwallet::identifier::{IdentifierFactory, IdentifierFactoryService, IdentifierSequence};
    let calls = Arc::new(AtomicUsize::new(0));
    let factory = IdentifierFactory::new(
        Arc::new(FixedClock {
            calls: Arc::clone(&calls),
        }),
        Arc::new(IdentifierSequence::default()),
    );
    let actual = uuid_bytes(&factory.generate().unwrap());
    let milliseconds = actual[..6]
        .iter()
        .fold(0u64, |value, byte| (value << 8) | u64::from(*byte));
    assert_eq!(milliseconds, 1_700_000_000_123);
    assert_eq!(actual[6] >> 4, 7);
    assert_eq!(actual[8] >> 6, 2);
    assert_eq!(calls.load(Ordering::SeqCst), 1);
}

#[test]
fn identifier_preserves_the_actual_clock_error_and_previous_identity() {
    use jwallet::identifier::{IdentifierFactory, IdentifierFactoryService, IdentifierSequence};
    struct FailingClock {
        error: Error,
        calls: Arc<AtomicUsize>,
    }
    impl jwallet::clock::ClockService for FailingClock {
        fn now(&self) -> Result<laravel::time::ZonedDateTime, Error> {
            self.calls.fetch_add(1, Ordering::SeqCst);
            Err(self.error.clone())
        }
    }
    let previous = Error::runtime("retained clock cause");
    let error = Error::from_parts(
        ErrorKind::Runtime,
        "clock failed",
        "19",
        jwallet::ErrorOrigin::External,
        Some(previous.clone()),
    );
    let calls = Arc::new(AtomicUsize::new(0));
    let factory = IdentifierFactory::new(
        Arc::new(FailingClock {
            error: error.clone(),
            calls: Arc::clone(&calls),
        }),
        Arc::new(IdentifierSequence::default()),
    );
    let actual = factory.generate().unwrap_err();
    assert!(actual.same_instance(&error));
    assert!(actual.previous().unwrap().same_instance(&previous));
    assert_eq!(calls.load(Ordering::SeqCst), 1);
}

#[test]
fn identifier_factories_share_a_monotonic_unique_sequence() {
    use jwallet::identifier::{IdentifierFactory, IdentifierFactoryService, IdentifierSequence};
    let calls = Arc::new(AtomicUsize::new(0));
    let clock: Arc<dyn jwallet::clock::ClockService> = Arc::new(FixedClock {
        calls: Arc::clone(&calls),
    });
    let sequence = Arc::new(IdentifierSequence::default());
    let first = IdentifierFactory::new(Arc::clone(&clock), Arc::clone(&sequence));
    let second = IdentifierFactory::new(clock, sequence);
    let mut previous = first.generate().unwrap();
    uuid_bytes(&previous);
    for index in 1..64 {
        let next = if index % 2 == 0 {
            first.generate()
        } else {
            second.generate()
        }
        .unwrap();
        uuid_bytes(&next);
        assert!(
            next > previous,
            "the shared sequence must advance across both factories"
        );
        previous = next;
    }
    assert_eq!(calls.load(Ordering::SeqCst), 64);
}
