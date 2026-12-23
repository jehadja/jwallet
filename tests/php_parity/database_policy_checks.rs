//! Source transaction-policy checks; primary originals and parity credit remain separate.
use jwallet::database::{
    ConnectionService, DatabaseService, Rollback, SourceCountable, TransactionFailure,
    TransactionValue, ValueDecision,
};
use jwallet::{Error, ErrorKind, ErrorOrigin};
use laravel::db::AnyConnection;
use std::{
    future::Future,
    pin::Pin,
    sync::{
        Arc, Mutex,
        atomic::{AtomicUsize, Ordering},
    },
};

fn application() -> laravel::Application {
    laravel::Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_envs([
            ("DB_CONNECTION", "sqlite"),
            ("DATABASE_URL", "sqlite::memory:"),
            ("DB_MAX_CONNECTIONS", "1"),
        ])
        .with_providers(|providers| {
            providers.add(jwallet::JwalletServiceProvider);
        })
        .create()
}
async fn fixture() -> (Arc<DatabaseService>, AnyConnection) {
    let service = laravel::resolve::<DatabaseService>().await.unwrap();
    let connection = laravel::resolve::<ConnectionService>()
        .await
        .unwrap()
        .get()
        .clone();
    assert!(
        !connection.in_transaction(),
        "outer policy must be observable"
    );
    connection
        .query("CREATE TABLE policy_values(id INTEGER PRIMARY KEY)")
        .statement()
        .await
        .unwrap();
    (service.into(), connection)
}
async fn insert(connection: &AnyConnection, id: i64) -> Result<(), Error> {
    connection
        .query("INSERT INTO policy_values(id) VALUES(?)")
        .bind(id)
        .insert()
        .await
        .map_err(Error::infrastructure)?;
    Ok(())
}
async fn rows(connection: &AnyConnection) -> i64 {
    connection
        .query("SELECT count(*) FROM policy_values")
        .scalar::<i64>()
        .await
        .unwrap()
        .unwrap()
}

#[derive(Clone, Copy)]
enum CountMode {
    Value(i64),
    Runtime,
    RollbackText,
}
struct Counter {
    connection: AnyConnection,
    calls: Arc<AtomicUsize>,
    trace: Arc<Mutex<Vec<&'static str>>>,
    mode: CountMode,
}
enum Payload {
    Counted(Counter),
    Text(String),
}
impl SourceCountable<Payload> for Counter {
    type CountFuture<'a> =
        Pin<Box<dyn Future<Output = Result<i64, TransactionFailure<Payload>>> + Send + 'a>>;
    fn source_count<'a>(&'a self) -> Self::CountFuture<'a>
    where
        Payload: 'a,
    {
        self.calls.fetch_add(1, Ordering::SeqCst);
        self.trace.lock().unwrap().push("count-created");
        Box::pin(async move {
            assert!(self.connection.in_transaction());
            self.trace.lock().unwrap().push("count-start");
            insert(&self.connection, 2).await?;
            self.trace.lock().unwrap().push("count-sql");
            match self.mode {
                CountMode::Value(count) => Ok(count),
                CountMode::Runtime => Err(Error::from_parts(
                    ErrorKind::Runtime,
                    "count failed",
                    "17",
                    ErrorOrigin::External,
                    None,
                )
                .into()),
                CountMode::RollbackText => {
                    Err(Rollback::new(Payload::Text("actual count payload".to_owned())).into())
                }
            }
        })
    }
}
impl TransactionValue for Payload {
    type Inspection<'a> =
        Pin<Box<dyn Future<Output = Result<ValueDecision, TransactionFailure<Self>>> + Send + 'a>>;
    fn inspect_value(&self) -> Self::Inspection<'_> {
        match self {
            Self::Text(_) => Box::pin(async { Ok(ValueDecision::Ordinary) }),
            Self::Counted(counter) => {
                counter.trace.lock().unwrap().push("inspection-created");
                Box::pin(async move { counter.source_count().await.map(ValueDecision::Counted) })
            }
        }
    }
}
fn counter(
    connection: &AnyConnection,
    mode: CountMode,
) -> (Payload, Arc<AtomicUsize>, Arc<Mutex<Vec<&'static str>>>) {
    let calls = Arc::new(AtomicUsize::new(0));
    let trace = Arc::new(Mutex::new(Vec::new()));
    (
        Payload::Counted(Counter {
            connection: connection.clone(),
            calls: calls.clone(),
            trace: trace.clone(),
            mode,
        }),
        calls,
        trace,
    )
}

#[laravel::test(app=application)]
async fn database_operational_baseline_commits_real_sql_and_returns_ordinary_value(
    _app: laravel::Application,
) {
    let (service, connection) = fixture().await;
    let returned = service
        .transaction(async || {
            assert!(connection.in_transaction());
            insert(&connection, 1).await?;
            Ok(String::from("ordinary actual return"))
        })
        .await
        .unwrap();
    assert_eq!(returned, "ordinary actual return");
    assert_eq!(rows(&connection).await, 1);
    assert!(!connection.in_transaction());
}

#[laravel::test(app=application)]
async fn outer_false_rolls_back_actual_sql(_app: laravel::Application) {
    let (service, connection) = fixture().await;
    let value = service
        .transaction(async || {
            insert(&connection, 1).await?;
            Ok(false)
        })
        .await
        .unwrap();
    assert!(!value);
    assert_eq!(rows(&connection).await, 0);
}
#[laravel::test(app=application)]
async fn outer_empty_vector_rolls_back_actual_sql(_app: laravel::Application) {
    let (service, connection) = fixture().await;
    let value = service
        .transaction(async || {
            insert(&connection, 1).await?;
            Ok(Vec::<String>::new())
        })
        .await
        .unwrap();
    assert!(value.is_empty());
    assert_eq!(rows(&connection).await, 0);
}
#[laravel::test(app=application)]
async fn outer_nonempty_vector_commits_actual_sql(_app: laravel::Application) {
    let (service, connection) = fixture().await;
    let value = service
        .transaction(async || {
            insert(&connection, 1).await?;
            Ok(vec![String::from("actual element")])
        })
        .await
        .unwrap();
    assert_eq!(value, ["actual element"]);
    assert_eq!(rows(&connection).await, 1);
}
#[laravel::test(app=application)]
async fn outer_count_runs_once_after_callback_return(_app: laravel::Application) {
    let (service, connection) = fixture().await;
    let (input, calls, trace) = counter(&connection, CountMode::Value(2));
    let _value = service
        .transaction(async || {
            trace.lock().unwrap().push("callback");
            insert(&connection, 1).await?;
            Ok(input)
        })
        .await
        .unwrap();
    assert_eq!(calls.load(Ordering::SeqCst), 1);
    assert_eq!(
        *trace.lock().unwrap(),
        [
            "callback",
            "inspection-created",
            "count-created",
            "count-start",
            "count-sql"
        ]
    );
}
#[laravel::test(app=application)]
async fn outer_zero_count_rolls_back_callback_and_count_sql(_app: laravel::Application) {
    let (service, connection) = fixture().await;
    let (input, _calls, _trace) = counter(&connection, CountMode::Value(0));
    let _value = service
        .transaction(async || {
            insert(&connection, 1).await?;
            Ok(input)
        })
        .await
        .unwrap();
    assert_eq!(rows(&connection).await, 0);
}
#[laravel::test(app=application)]
async fn outer_positive_count_commits_both_real_sql_writes(_app: laravel::Application) {
    let (service, connection) = fixture().await;
    let (input, _calls, _trace) = counter(&connection, CountMode::Value(2));
    let _value = service
        .transaction(async || {
            insert(&connection, 1).await?;
            Ok(input)
        })
        .await
        .unwrap();
    assert_eq!(rows(&connection).await, 2);
}
#[laravel::test(app=application)]
async fn outer_negative_count_also_commits_both_sql_writes(_app: laravel::Application) {
    let (service, connection) = fixture().await;
    let (input, _calls, _trace) = counter(&connection, CountMode::Value(-1));
    let _value = service
        .transaction(async || {
            insert(&connection, 1).await?;
            Ok(input)
        })
        .await
        .unwrap();
    assert_eq!(rows(&connection).await, 2);
}
#[laravel::test(app=application)]
async fn count_runtime_error_wraps_with_exact_metadata(_app: laravel::Application) {
    let (service, connection) = fixture().await;
    let (input, _calls, _trace) = counter(&connection, CountMode::Runtime);
    let error = match service
        .transaction(async || {
            insert(&connection, 1).await?;
            Ok(input)
        })
        .await
    {
        Err(error) => error,
        Ok(_) => panic!("count Runtime17 was never thrown/wrapped"),
    };
    assert_eq!(error.kind(), ErrorKind::TransactionFailed);
    assert_eq!(error.code(), "1024");
    assert_eq!(error.origin(), ErrorOrigin::Package);
    assert_eq!(error.message(), "Transaction failed. Message: count failed");
    let previous = error.previous().unwrap();
    assert_eq!(previous.kind(), ErrorKind::Runtime);
    assert_eq!(previous.code(), "17");
    assert_eq!(previous.message(), "count failed");
    assert_eq!(rows(&connection).await, 0);
}
#[laravel::test(app=application)]
async fn count_thrown_rollback_returns_actual_text_payload(_app: laravel::Application) {
    let (service, connection) = fixture().await;
    let (input, _calls, _trace) = counter(&connection, CountMode::RollbackText);
    let value = service
        .transaction(async || {
            insert(&connection, 1).await?;
            Ok(input)
        })
        .await
        .unwrap();
    let Payload::Text(actual) = value else {
        panic!("lost count-thrown payload tag")
    };
    assert_eq!(actual, "actual count payload");
    assert_eq!(rows(&connection).await, 0);
}
#[laravel::test(app=application)]
async fn explicit_true_control_rolls_back_without_false_classification(_app: laravel::Application) {
    let (service, connection) = fixture().await;
    let value = service
        .transaction_controlled(async || {
            insert(&connection, 1).await?;
            Err::<bool, _>(Rollback::new(true).into())
        })
        .await
        .unwrap();
    assert!(value);
    assert_eq!(rows(&connection).await, 0);
}
#[laravel::test(app=application)]
async fn explicit_countable_control_never_counts_payload(_app: laravel::Application) {
    let (service, connection) = fixture().await;
    let (payload, calls, trace) = counter(&connection, CountMode::Runtime);
    let value = service
        .transaction_controlled(async || {
            insert(&connection, 1).await?;
            Err::<Payload, _>(Rollback::new(payload).into())
        })
        .await
        .unwrap();
    assert!(matches!(value, Payload::Counted(_)));
    assert_eq!(calls.load(Ordering::SeqCst), 0);
    assert!(trace.lock().unwrap().is_empty());
    assert_eq!(rows(&connection).await, 0);
}
#[laravel::test(app=application)]
async fn nested_false_preserves_caller_writes_without_savepoint(_app: laravel::Application) {
    let (service, connection) = fixture().await;
    let starts = Arc::new(AtomicUsize::new(0));
    let observed = starts.clone();
    connection.before_starting_transaction(move |_name, _level| {
        observed.fetch_add(1, Ordering::SeqCst);
        Ok(())
    });
    connection
        .transaction(async |_tx| {
            let value = service
                .transaction(async || {
                    insert(&connection, 1).await?;
                    Ok(false)
                })
                .await
                .map_err(laravel::Error::from)?;
            assert!(!value);
            assert_eq!(starts.load(Ordering::SeqCst), 1);
            Ok(())
        })
        .await
        .unwrap();
    assert_eq!(rows(&connection).await, 1);
}
#[laravel::test(app=application)]
async fn nested_caught_runtime_does_not_undo_callback_write(_app: laravel::Application) {
    let (service, connection) = fixture().await;
    let thrown = Error::runtime("caught");
    let retained_runtime = thrown.clone();
    connection
        .transaction(async |_tx| {
            let error = service
                .transaction(async || {
                    insert(&connection, 1).await?;
                    Err::<(), Error>(thrown)
                })
                .await
                .unwrap_err();
            assert_eq!(error.kind(), ErrorKind::TransactionFailed);
            assert_eq!(error.origin(), ErrorOrigin::Package);
            assert_eq!(error.code(), "1024");
            assert_eq!(error.message(), "Transaction failed. Message: caught");
            let previous = error.previous().unwrap();
            assert_eq!(previous.kind(), ErrorKind::Runtime);
            assert_eq!(previous.code(), "0");
            assert_eq!(previous.message(), "caught");
            assert!(previous.same_instance(&retained_runtime));
            Ok(())
        })
        .await
        .unwrap();
    assert_eq!(rows(&connection).await, 1);
}
#[laravel::test(app=application)]
async fn nested_countable_never_constructs_inspection(_app: laravel::Application) {
    let (service, connection) = fixture().await;
    let (input, calls, trace) = counter(&connection, CountMode::Runtime);
    connection
        .transaction(async |_tx| {
            let _value = service
                .transaction(async || {
                    insert(&connection, 1).await?;
                    Ok(input)
                })
                .await
                .map_err(laravel::Error::from)?;
            Ok(())
        })
        .await
        .unwrap();
    assert_eq!(calls.load(Ordering::SeqCst), 0);
    assert!(trace.lock().unwrap().is_empty());
    assert_eq!(rows(&connection).await, 1);
}

#[derive(Debug)]
struct ActualPackageError {
    identity: Arc<()>,
}
impl std::fmt::Display for ActualPackageError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("actual package failure")
    }
}
impl std::error::Error for ActualPackageError {}
impl jwallet::PackageException for ActualPackageError {
    fn code(&self) -> &str {
        "17"
    }
    fn identity(&self) -> &'static str {
        "Jwallet\\Tests\\ActualPackageError"
    }
}
#[laravel::test(app=application)]
async fn thrown_package_exception_retains_actual_identity(_app: laravel::Application) {
    let (service, connection) = fixture().await;
    let identity = Arc::new(());
    let error = Error::from_package(ActualPackageError {
        identity: identity.clone(),
    });
    let result = service
        .transaction(async || {
            insert(&connection, 1).await?;
            Err::<(), Error>(error)
        })
        .await
        .unwrap_err();
    assert_eq!(result.origin(), ErrorOrigin::Package);
    assert_eq!(result.code(), "17");
    assert!(Arc::ptr_eq(
        &result
            .package_exception::<ActualPackageError>()
            .unwrap()
            .identity,
        &identity
    ));
    assert_eq!(rows(&connection).await, 0);
}
#[laravel::test(app=application)]
async fn runtime_with_package_cause_stays_runtime_and_is_wrapped_once(_app: laravel::Application) {
    let (service, _connection) = fixture().await;
    let identity = Arc::new(());
    let cause = Error::from_package(ActualPackageError {
        identity: identity.clone(),
    });
    let thrown = Error::runtime("outer runtime").with_previous(cause);
    let retained_runtime_handle = thrown.clone();
    let result = service
        .transaction(async || Err::<(), Error>(thrown))
        .await
        .unwrap_err();
    assert_eq!(result.kind(), ErrorKind::TransactionFailed);
    assert_eq!(
        result.message(),
        "Transaction failed. Message: outer runtime"
    );
    assert_eq!(result.code(), "1024");
    let previous = result.previous().unwrap();
    assert_eq!(previous.kind(), ErrorKind::Runtime);
    assert_eq!(previous.message(), "outer runtime");
    assert!(previous.same_instance(&retained_runtime_handle));
    assert!(Arc::ptr_eq(
        &previous
            .previous()
            .unwrap()
            .package_exception::<ActualPackageError>()
            .unwrap()
            .identity,
        &identity
    ));
}
#[laravel::test(app=application)]
async fn returned_error_is_an_ordinary_object_and_keeps_message_allocation(
    _app: laravel::Application,
) {
    let (service, connection) = fixture().await;
    let value = Error::runtime("returned ordinary object");
    let original_buffer = value.message().as_ptr() as usize;
    let returned = service
        .transaction(async || {
            insert(&connection, 1).await?;
            Ok(value)
        })
        .await
        .unwrap();
    assert_eq!(returned.kind(), ErrorKind::Runtime);
    assert_eq!(returned.message(), "returned ordinary object");
    assert_eq!(returned.message().as_ptr() as usize, original_buffer);
    assert_eq!(rows(&connection).await, 1);
}

#[laravel::test(app = application)]
async fn nested_explicit_control_keeps_payload_uninspected_and_caller_sql(
    _app: laravel::Application,
) {
    let (service, connection) = fixture().await;
    let (payload, calls, trace) = counter(&connection, CountMode::Runtime);
    let returned = connection
        .transaction(async |_tx| {
            service
                .transaction_controlled(async || {
                    insert(&connection, 1).await?;
                    Err::<Payload, _>(Rollback::new(payload).into())
                })
                .await
                .map_err(laravel::Error::from)
        })
        .await
        .unwrap();
    let Payload::Counted(actual) = returned else {
        panic!("nested explicit rollback lost its actual payload variant")
    };
    assert!(Arc::ptr_eq(&actual.calls, &calls));
    assert_eq!(calls.load(Ordering::SeqCst), 0);
    assert!(trace.lock().unwrap().is_empty());
    assert_eq!(rows(&connection).await, 1);
}
