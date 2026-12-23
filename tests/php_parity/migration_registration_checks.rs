//! Real package migrations; process isolation keeps global flag changes out of other tests.
use jwallet::config::WalletConfigure;
use laravel::testing::prelude::*;

const CHILD: &str = "migration_registration_checks::migration_registration_child";
const ROLE: &str = "JWALLET_MIGRATION_REGISTRATION_ROLE";
const TABLES: [&str; 4] = ["wallets", "transactions", "transfers", "wallet_purchases"];
const MIGRATIONS: [&str; 5] = [
    "2026_12_07_000001_create_wallets",
    "2026_12_07_000002_create_transactions",
    "2026_12_07_000003_create_transfers",
    "2026_12_07_000004_create_purchases",
    "2026_12_23_000001_index_transfer_history",
];

fn isolated(role: &str) {
    let output = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--exact", CHILD, "--nocapture", "--test-threads=1"])
        .env(ROLE, role)
        .output()
        .unwrap();
    let stdout = String::from_utf8(output.stdout).unwrap();
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert!(
        output.status.success(),
        "migration child {role} failed: {:?}\n{stdout}\n{stderr}",
        output.status.code()
    );
    assert!(stdout.contains("running 1 test"), "{stdout}");
    assert!(
        stdout.contains("test result: ok. 1 passed; 0 failed; 0 ignored"),
        "{stdout}"
    );
    assert!(
        stdout.contains(&format!("MIGRATION_REGISTRATION_DONE:{role}")),
        "child did not complete actual command/schema checks: {stdout}"
    );
    println!("{stdout}");
}

fn package_app() -> laravel::Application {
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

// Runtime only, like the existing isolated WalletConfigure controls: no app is
// created and no global mutation occurs in ordinary parent-suite execution.
#[laravel::test]
async fn migration_registration_child() {
    let Ok(role) = std::env::var(ROLE) else {
        return;
    };
    let configuration = WalletConfigure::new();
    assert!(configuration.is_runs_migrations(), "fresh child default");
    let enabled = match role.as_str() {
        "default" => true,
        "ignore" => {
            configuration.ignore_migrations();
            false
        }
        "reset" => {
            configuration.ignore_migrations();
            assert!(!configuration.is_runs_migrations());
            configuration.reset();
            true
        }
        _ => panic!("unknown explicitly selected migration role: {role}"),
    };
    // The native mapping configures the flag before provider registration/create.
    let app = package_app();
    assert_eq!(configuration.is_runs_migrations(), enabled);
    assert_eq!(WalletConfigure::new().is_runs_migrations(), enabled);
    app.scope(async || {
        let connection = laravel::db::default_connection().unwrap();
        assert_eq!(connection.driver(), laravel::db::Driver::Sqlite);
        for table in TABLES {
            assert!(
                !connection.schema().has_table(table).await.unwrap(),
                "package-only host must not create {table} before migrate"
            );
        }
    })
    .await;

    let migrated = app.command_args(["migrate", "--force"]).await;
    migrated.assert_successful();
    println!("ACTUAL_MIGRATE:{role}\n{}", migrated.output());
    app.scope(async || {
        let connection = laravel::db::default_connection().unwrap();
        for table in TABLES {
            assert_eq!(
                connection.schema().has_table(table).await.unwrap(),
                enabled,
                "actual package table {table} must follow pre-create role {role}"
            );
        }
    })
    .await;

    let status = app.command_args(["migrate:status"]).await;
    status.assert_successful();
    println!("ACTUAL_MIGRATION_STATUS:{role}\n{}", status.output());
    for name in MIGRATIONS {
        if enabled {
            assert_eq!(status.output().matches(name).count(), 1, "{name}");
            let row = status
                .output()
                .lines()
                .find(|row| row.contains(name))
                .unwrap();
            assert!(row.contains("ran"), "migration did not actually run: {row}");
            assert!(!row.contains("pending"), "{row}");
        } else {
            status.assert_output_missing(name);
        }
    }
    if !enabled {
        status.assert_error_output_contains("No migrations found.");
    }
    println!("MIGRATION_REGISTRATION_DONE:{role}");
}

#[test]
fn default_registers_and_runs_the_actual_package_migrations() {
    isolated("default");
}

#[test]
fn ignore_before_create_does_not_register_or_run_package_migrations() {
    isolated("ignore");
}

#[test]
fn reset_before_create_restores_actual_package_migration_registration() {
    isolated("reset");
}
