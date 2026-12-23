//! UNREGISTERED SOURCE DRAFT: pinned DatabaseService catch policy; not executed.
//! Explicit typed thrown payloads below test transaction policy, not PHP parser production.
//! Existing package RecordNotFound/512 is NOT the SDK missing-query family.
use jwallet::database::{ConnectionService, DatabaseService, Rollback};
use jwallet::{Error, ErrorKind, ErrorOrigin};
use laravel::db::AnyConnection;
use std::sync::Arc;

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
    assert!(!connection.in_transaction());
    connection
        .query("CREATE TABLE failure_values(id INTEGER PRIMARY KEY)")
        .statement()
        .await
        .unwrap();
    (service.into(), connection)
}
async fn insert(connection: &AnyConnection, id: i64) -> Result<(), Error> {
    connection
        .query("INSERT INTO failure_values(id) VALUES(?)")
        .bind(id)
        .insert()
        .await
        .map_err(Error::from_framework_transport)?;
    Ok(())
}
async fn rows(connection: &AnyConnection) -> i64 {
    connection
        .query("SELECT COUNT(*) FROM failure_values")
        .scalar::<i64>()
        .await
        .unwrap()
        .unwrap()
}
fn assert_wrapped(actual: &Error, thrown: &Error) {
    assert_eq!(
        (actual.kind(), actual.origin(), actual.code()),
        (ErrorKind::TransactionFailed, ErrorOrigin::Package, "1024")
    );
    assert_eq!(
        actual.message(),
        format!("Transaction failed. Message: {}", thrown.message())
    );
    assert!(actual.previous().unwrap().same_instance(thrown));
}

#[laravel::test(app=application)]
async fn all_external_thrown_categories_roll_back_real_sql_and_wrap_actual_outer_error(
    _app: laravel::Application,
) {
    let (service, connection) = fixture().await;
    let thrown_values = [
        Error::from_parts(
            ErrorKind::Type,
            "controlled type failure",
            "0",
            ErrorOrigin::External,
            None,
        ),
        Error::from_parts(
            ErrorKind::NumberFormat,
            "controlled numeric failure",
            "0",
            ErrorOrigin::External,
            None,
        ),
        Error::exception("controlled host exception"),
    ];
    for (index, thrown) in thrown_values.into_iter().enumerate() {
        let retained = thrown.clone();
        let actual = service
            .transaction(async || {
                insert(&connection, index as i64 + 1).await?;
                Err::<(), Error>(thrown)
            })
            .await
            .unwrap_err();
        assert_wrapped(&actual, &retained);
        assert_eq!(rows(&connection).await, 0);
        assert!(!connection.in_transaction());
    }
}

#[laravel::test(app=application)]
async fn external_outer_exception_with_package_previous_still_wraps(_app: laravel::Application) {
    let (service, connection) = fixture().await;
    let cause = Error::missing_records(vec!["actual missing package key".to_owned()]);
    let thrown = Error::exception("outer host exception").with_previous(cause.clone());
    let retained = thrown.clone();
    let actual = service
        .transaction(async || {
            insert(&connection, 1).await?;
            Err::<(), Error>(thrown)
        })
        .await
        .unwrap_err();
    assert_wrapped(&actual, &retained);
    assert!(
        actual
            .previous()
            .unwrap()
            .previous()
            .unwrap()
            .same_instance(&cause)
    );
    assert_eq!(rows(&connection).await, 0);
}

#[laravel::test(app=application)]
async fn returned_error_is_ordinary_and_explicit_rollback_keeps_payload_identity(
    _app: laravel::Application,
) {
    let (service, connection) = fixture().await;
    let value = Error::exception("ordinary returned object");
    let retained = value.clone();
    let actual = service
        .transaction(async || {
            insert(&connection, 1).await?;
            Ok(value)
        })
        .await
        .unwrap();
    assert!(actual.same_instance(&retained));
    assert_eq!(rows(&connection).await, 1);
    let payload = Error::exception("explicit rollback result object");
    let retained_payload = payload.clone();
    let actual = service
        .transaction_controlled(async || {
            insert(&connection, 2).await?;
            Err::<Error, _>(Rollback::new(payload).into())
        })
        .await
        .unwrap();
    assert!(actual.same_instance(&retained_payload));
    assert_eq!(rows(&connection).await, 1);
}

#[laravel::test(app=application)]
async fn nested_caught_external_throw_wraps_without_undoing_callers_sql(
    _app: laravel::Application,
) {
    let (service, connection) = fixture().await;
    let thrown = Error::exception("nested actual exception");
    let retained = thrown.clone();
    connection
        .transaction(async |_tx| {
            let actual = service
                .transaction(async || {
                    insert(&connection, 1).await?;
                    Err::<(), Error>(thrown)
                })
                .await
                .unwrap_err();
            assert_wrapped(&actual, &retained);
            assert_eq!(rows(&connection).await, 1);
            Ok(())
        })
        .await
        .unwrap();
    assert_eq!(rows(&connection).await, 1);
}

#[laravel::model::model(table = "failure_values")]
pub struct MissingRecord {
    pub id: i64,
}
#[derive(laravel::db::FromRow)]
struct MissingRow {
    id: i64,
}

#[laravel::test(app=application)]
async fn actual_sdk_missing_query_errors_bypass_package_wrapping_and_keep_native_causes(
    _app: laravel::Application,
) {
    let (service, connection) = fixture().await;
    // Proposed public mapping/accessor prerequisites: ErrorKind::RecordsNotFound
    // and Error::native_error<T>(); this remains uncompiled source preparation.
    // first_or_fail is ModelNotFound; sole is RecordNotFound. PHP's model failure
    // subclasses RecordsNotFoundException, unlike these two independent Rust types.
    let mut retained = None;
    let actual = service
        .transaction(async || {
            insert(&connection, 1).await?;
            let missing = MissingRecord::query()
                .filter(MissingRecord::id.eq(999_i64))
                .first_or_fail()
                .await
                .expect_err("actual missing model query");
            assert!(missing.is::<laravel::model::ModelNotFound>());
            let mapped = Error::from_framework_transport(missing);
            retained = Some(mapped.clone());
            Err::<(), Error>(mapped)
        })
        .await
        .unwrap_err();
    assert_eq!(actual.origin(), ErrorOrigin::External);
    assert_eq!(actual.kind(), ErrorKind::RecordsNotFound);
    let retained = retained.take().unwrap();
    assert!(actual.same_instance(&retained));
    assert!(std::ptr::eq(
        actual
            .native_error::<laravel::model::ModelNotFound>()
            .unwrap(),
        retained
            .native_error::<laravel::model::ModelNotFound>()
            .unwrap()
    ));
    assert!(actual.previous().is_none());
    assert_eq!(rows(&connection).await, 0);
    let mut retained = None;
    let actual = service
        .transaction(async || {
            insert(&connection, 1).await?;
            let missing = match laravel::db::table("failure_values")
                .filter(laravel::db::col("id").eq(999_i64))
                .sole::<MissingRow>()
                .await
            {
                Err(actual) => actual,
                Ok(row) => panic!("unexpected actual row {}", row.id),
            };
            assert!(missing.is::<laravel::db::RecordNotFound>());
            let mapped = Error::from_framework_transport(missing);
            retained = Some(mapped.clone());
            Err::<(), Error>(mapped)
        })
        .await
        .unwrap_err();
    assert_eq!(actual.origin(), ErrorOrigin::External);
    assert_eq!(actual.kind(), ErrorKind::RecordsNotFound);
    let retained = retained.take().unwrap();
    assert!(actual.same_instance(&retained));
    assert!(std::ptr::eq(
        actual
            .native_error::<laravel::db::RecordNotFound>()
            .unwrap(),
        retained
            .native_error::<laravel::db::RecordNotFound>()
            .unwrap()
    ));
    assert!(actual.previous().is_none());
    assert_eq!(rows(&connection).await, 0);
}
