use laravel::db::{self, AnyConnection};
use std::sync::{Arc, Mutex};

fn application() -> laravel::Application {
    laravel::Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_envs([
            ("DB_CONNECTION", "sqlite"),
            ("DATABASE_URL", "sqlite::memory:"),
            ("DB_MAX_CONNECTIONS", "1"),
        ])
        .with_config(|config, _env| {
            let default = config.database.default.clone();
            let other = config.database.connections.get(&default).unwrap().clone();
            config.database.add_connection("other", other);
        })
        .create()
}

// Capability prototype only: source outer false/empty and error policies remain
// separate Jwallet work. A nested call runs without an SDK savepoint.
async fn join_or_open<T, F>(connection: &AnyConnection, callback: F) -> laravel::Result<T>
where
    F: AsyncFnOnce() -> laravel::Result<T>,
{
    if connection.in_transaction() {
        callback().await
    } else {
        connection.transaction(async |_tx| callback().await).await
    }
}

#[laravel::test(app = application)]
async fn selected_task_connection_and_detached_status(
    _app: laravel::Application,
) -> laravel::Result<()> {
    let selected = db::default_connection()?;
    let other = db::connection("other")?;
    assert!(!selected.in_transaction());
    assert!(!other.in_transaction());
    selected
        .transaction(async |_tx| {
            assert!(selected.in_transaction());
            assert!(!other.in_transaction());
            assert!(!selected.clone().outside_transaction().in_transaction());
            other
                .transaction(async |_other_tx| {
                    assert!(selected.in_transaction());
                    assert!(other.in_transaction());
                    Ok(())
                })
                .await?;
            assert!(!other.in_transaction());
            Ok(())
        })
        .await?;
    assert!(!selected.in_transaction());
    Ok(())
}

#[laravel::test(app = application)]
async fn nested_bypass_preserves_caught_error_writes_without_savepoint(
    _app: laravel::Application,
) -> laravel::Result<()> {
    let connection = db::default_connection()?;
    connection
        .query("CREATE TABLE probe_values (id INTEGER PRIMARY KEY)")
        .statement()
        .await?;
    let starts = Arc::new(Mutex::new(Vec::new()));
    let capture = starts.clone();
    connection.before_starting_transaction(move |name, level| {
        capture.lock().unwrap().push((name.to_owned(), level));
        Ok(())
    });
    connection
        .transaction(async |_tx| {
            assert_eq!(starts.lock().unwrap().len(), 1);
            for _ in 0..5 {
                assert!(connection.in_transaction());
            }
            let returned = join_or_open(&connection, async || {
                connection
                    .query("INSERT INTO probe_values(id) VALUES(1)")
                    .insert()
                    .await?;
                Ok(false)
            })
            .await?;
            assert!(!returned);
            let error = join_or_open(&connection, async || {
                connection
                    .query("INSERT INTO probe_values(id) VALUES(2)")
                    .insert()
                    .await?;
                Err::<(), _>(laravel::Error::msg("caught marker"))
            })
            .await
            .unwrap_err();
            assert_eq!(error.to_string(), "caught marker");
            assert_eq!(
                starts.lock().unwrap().len(),
                1,
                "pure predicate and nested bypass add no transaction/savepoint"
            );
            Ok(())
        })
        .await?;
    assert_eq!(
        connection
            .query("SELECT count(*) FROM probe_values")
            .scalar::<i64>()
            .await?,
        Some(2)
    );
    assert!(!connection.in_transaction());
    Ok(())
}

#[laravel::test(app = application)]
async fn rollback_clears_scope_and_preserves_original_error(
    _app: laravel::Application,
) -> laravel::Result<()> {
    let connection = db::default_connection()?;
    connection
        .query("CREATE TABLE probe_values(id INTEGER PRIMARY KEY)")
        .statement()
        .await?;
    let error = join_or_open(&connection, async || {
        assert!(connection.in_transaction());
        connection
            .query("INSERT INTO probe_values(id) VALUES(1)")
            .insert()
            .await?;
        Err::<(), _>(laravel::Error::msg("rollback marker"))
    })
    .await
    .unwrap_err();
    assert_eq!(error.to_string(), "rollback marker");
    assert!(!connection.in_transaction());
    assert_eq!(
        connection
            .query("SELECT count(*) FROM probe_values")
            .scalar::<i64>()
            .await?,
        Some(0)
    );
    Ok(())
}

#[laravel::test(app = application)]
async fn inherited_frame_does_not_report_a_child_task_join(
    _app: laravel::Application,
) -> laravel::Result<()> {
    let connection = db::default_connection()?;
    connection
        .transaction(async |_tx| {
            assert!(connection.in_transaction());
            let child = connection.clone();
            let active = laravel::task::spawn(async move { child.in_transaction() }).await?;
            assert!(!active);
            Ok(())
        })
        .await?;
    Ok(())
}
