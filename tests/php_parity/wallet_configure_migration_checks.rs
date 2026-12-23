// Additional isolated controls derived from pinned WalletConfigure.php (MIT).
// Baseline, reached assertions and implementation status are recorded separately.
// Source: pinned WalletConfigure.php; original service test remains untouched.
use jwallet::config::WalletConfigure;
use std::sync::Arc;

const CHILD_ID: &str = "wallet_configure_migration_checks::migration_flag_child";
const MODE: &str = "JWALLET_CONFIGURE_CHILD_MODE";

fn isolated(mode: &str) {
    let output = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--exact", CHILD_ID, "--nocapture", "--test-threads=1"])
        .env(MODE, mode)
        .output()
        .unwrap();
    let stdout = String::from_utf8(output.stdout).unwrap();
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert!(
        output.status.success(),
        "child scenario {mode} failed: status={:?}\n{stdout}\n{stderr}",
        output.status.code()
    );
    assert!(
        stdout.contains("running 1 test"),
        "zero/incorrect child selection: {stdout}"
    );
    assert!(
        stdout.contains("test result: ok. 1 passed; 0 failed; 0 ignored"),
        "incomplete child selection/result: {stdout}"
    );
    assert!(
        stdout.contains(&format!("JWALLET_CONFIGURE_SCENARIO_DONE:{mode}")),
        "child scenario did not finish: {stdout}"
    );
}

async fn configured_handle(app: &laravel::Application) -> Arc<WalletConfigure> {
    app.scope(async || {
        let handle: Arc<WalletConfigure> =
            laravel::resolve::<WalletConfigure>().await.unwrap().into();
        handle
    })
    .await
}

// No app argument/factory: SDK test macro supplies a runtime only. The mode
// guard precedes every model/app construction and mutation. Ordinary full-suite
// execution returns without changing parent-process state.
#[laravel::test]
async fn migration_flag_child() {
    let Ok(mode) = std::env::var(MODE) else {
        return;
    };
    match mode.as_str() {
        "readiness" => {
            let direct = WalletConfigure::new();
            assert!(direct.is_runs_migrations());
            let constructed_default = WalletConfigure::default();
            assert!(constructed_default.is_runs_migrations());
            let app = crate::support::app_builder().create();
            let actual = configured_handle(&app).await;
            assert!(actual.is_runs_migrations());
        }
        "idempotent" => {
            let handle = WalletConfigure::new();
            assert!(handle.is_runs_migrations());
            let _: () = handle.ignore_migrations();
            assert!(!handle.is_runs_migrations());
            let _: () = handle.ignore_migrations();
            assert!(!handle.is_runs_migrations());
            let _: () = handle.reset();
            assert!(handle.is_runs_migrations());
            let _: () = handle.reset();
            assert!(handle.is_runs_migrations());
        }
        "construction" => {
            let first = WalletConfigure::new();
            assert!(first.is_runs_migrations());
            first.ignore_migrations();
            assert!(!first.is_runs_migrations());
            let later_new = WalletConfigure::new();
            assert!(!later_new.is_runs_migrations());
            assert!(!first.is_runs_migrations());
            let later_default = WalletConfigure::default();
            assert!(!later_default.is_runs_migrations());
            assert!(!first.is_runs_migrations());
            later_default.reset();
            assert!(first.is_runs_migrations());
            assert!(later_new.is_runs_migrations());
        }
        "two_apps" => {
            // Fresh child initially has no app; ignore must precede actual
            // provider registration, boot and lazy service resolution.
            let direct = WalletConfigure::new();
            assert!(direct.is_runs_migrations());
            direct.ignore_migrations();
            assert!(!direct.is_runs_migrations());

            let first_app = crate::support::app_builder().create();
            assert!(!direct.is_runs_migrations());
            let first = configured_handle(&first_app).await;
            assert!(!first.is_runs_migrations());
            assert!(!direct.is_runs_migrations());

            // A distinct builder/create call: not a clone of the first app.
            let second_app = crate::support::app_builder().create();
            assert!(!direct.is_runs_migrations());
            let second = configured_handle(&second_app).await;
            assert!(!second.is_runs_migrations());
            assert!(!first.is_runs_migrations());

            first.reset();
            assert!(second.is_runs_migrations());
            assert!(direct.is_runs_migrations());
            second.ignore_migrations();
            assert!(!first.is_runs_migrations());
            assert!(!direct.is_runs_migrations());
            let first_again = configured_handle(&first_app).await;
            assert!(!first_again.is_runs_migrations());
            first_again.reset();
            assert!(first.is_runs_migrations());
            assert!(second.is_runs_migrations());
        }
        "native_thread" => {
            let first = WalletConfigure::new();
            assert!(first.is_runs_migrations());
            first.ignore_migrations();
            assert!(!first.is_runs_migrations());
            std::thread::spawn(|| {
                let other_thread = WalletConfigure::new();
                assert!(!other_thread.is_runs_migrations());
                other_thread.reset();
                assert!(other_thread.is_runs_migrations());
            })
            .join()
            .expect("actual child thread completes all assertions");
            assert!(first.is_runs_migrations());
        }
        _ => panic!("unknown explicit WalletConfigure scenario: {mode}"),
    }
    println!("JWALLET_CONFIGURE_SCENARIO_DONE:{mode}");
}

#[test]
fn operational_shared_read_readiness() {
    isolated("readiness");
}

#[test]
fn repeated_ignore_and_reset_keep_source_bool_and_void_contract() {
    isolated("idempotent");
}

#[test]
fn new_and_default_do_not_reset_existing_process_flag() {
    isolated("construction");
}

#[test]
fn two_actual_provider_apps_and_existing_handles_share_process_flag() {
    isolated("two_apps");
}

#[test]
fn native_thread_observes_and_changes_the_same_process_flag() {
    isolated("native_thread");
}
