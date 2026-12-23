//! A financial movement belongs to its actual connection, not the innermost other frame.
use crate::support::{models::TestFixtureProvider, users::UserFactory};
use jwallet::{
    bookkeeper::BookkeeperService,
    events::{BalanceUpdatedEvent, TransactionCreatedEvent},
    models::{TransactionType, Wallet},
    state::WalletKey,
};
use std::sync::{Arc, Mutex};

#[derive(Clone, Debug, Eq, PartialEq)]
enum Observed {
    Transaction {
        id: i64,
        wallet: i64,
        kind: TransactionType,
    },
    Balance {
        wallet: i64,
        balance: String,
    },
}
#[derive(Default)]
struct Trace(Mutex<Vec<Observed>>);

fn app() -> laravel::Application {
    let trace = Arc::new(Trace::default());
    let stored = trace.clone();
    laravel::Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_envs([
            ("DB_CONNECTION", "sqlite"),
            ("DATABASE_URL", "sqlite::memory:"),
            ("DB_MAX_CONNECTIONS", "1"),
        ])
        .with_config(|config, _| {
            let name = config.database.default.clone();
            let connection = config
                .database
                .connections
                .get(&name)
                .unwrap()
                .clone()
                .initialize("PRAGMA foreign_keys = OFF");
            config.database.add_connection(name, connection.clone());
            config.database.add_connection("other", connection);
        })
        .with_providers(|providers| {
            providers.add(jwallet::JwalletServiceProvider);
            providers.add(TestFixtureProvider);
        })
        .with_services(move |services| {
            let stored = stored.clone();
            services.singleton_as(move |_| {
                let stored = stored.clone();
                async move { Ok(stored) }
            });
        })
        .with_events(move |events, _| {
            let transactions = trace.clone();
            events.listen_at_dispatch(
                move |event: laravel::event::Event<TransactionCreatedEvent>| {
                    let trace = transactions.clone();
                    async move {
                        trace.0.lock().unwrap().push(Observed::Transaction {
                            id: event.id,
                            wallet: event.wallet_id,
                            kind: event.transaction_type,
                        });
                        Ok::<(), laravel::Error>(())
                    }
                },
            );
            events.listen_at_dispatch(move |event: laravel::event::Event<BalanceUpdatedEvent>| {
                let trace = trace.clone();
                async move {
                    trace.0.lock().unwrap().push(Observed::Balance {
                        wallet: event.wallet_id,
                        balance: event.balance.clone(),
                    });
                    Ok::<(), laravel::Error>(())
                }
            });
        })
        .create()
}

fn key(value: Option<WalletKey>) -> i64 {
    match value {
        Some(WalletKey::Integer(id)) => id,
        other => panic!("actual persisted financial key expected: {other:?}"),
    }
}
async fn raw_balance(
    connection: &laravel::db::AnyConnection,
    wallet: &Wallet,
) -> laravel::Result<String> {
    Ok(connection
        .table(jwallet::persistence::physical(&wallet.get_table()))
        .filter(laravel::db::col("id").eq(key(wallet.key())))
        .select(["balance"])
        .first::<String>()
        .await?
        .expect("actual wallet SQL row"))
}
async fn ledger_count(connection: &laravel::db::AnyConnection) -> laravel::Result<u64> {
    connection
        .table(jwallet::persistence::physical(
            &jwallet::persistence::transaction_table(),
        ))
        .count()
        .await
}

#[derive(Debug)]
struct RollbackOther;
impl std::fmt::Display for RollbackOther {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("roll back only connection B")
    }
}
impl std::error::Error for RollbackOther {}

#[laravel::test(app=app)]
async fn enclosing_connection_keeps_its_financial_stage_when_innermost_other_connection_rolls_back(
    _app: laravel::Application,
) -> laravel::Result<()> {
    let first = laravel::db::default_connection()?;
    let other = laravel::db::connection("other")?;
    assert_eq!(first.driver(), laravel::db::Driver::Sqlite);
    assert_eq!(other.driver(), laravel::db::Driver::Sqlite);
    assert_ne!(first.name(), other.name());
    let user = UserFactory::create().await.unwrap();
    let wallet = user.wallet().await?;
    wallet.save_or_fail().await?;
    let wallet_id = key(wallet.key());
    let trace = laravel::resolve::<Trace>().await?;
    assert!(trace.0.lock().unwrap().is_empty());
    assert_eq!(raw_balance(&first, &wallet).await?, "0");
    assert_eq!(ledger_count(&first).await?, 0);
    let mut transaction_id = None;

    first
        .transaction(async |_outer| {
            let first_scope = first.transaction_scope().unwrap().id();
            let failed: laravel::Result<()> = other
                .transaction(async |_inner| {
                    assert!(other.in_transaction());
                    assert_ne!(other.transaction_scope().unwrap().id(), first_scope);
                    assert_eq!(first.transaction_scope().unwrap().id(), first_scope);
                    assert_eq!(other.query("SELECT 1").scalar::<i64>().await?, Some(1));
                    let transaction = user.deposit(10).await?;
                    transaction_id = Some(key(transaction.key()));
                    assert_eq!(user.balance_int().await?, 10);
                    assert_eq!(ledger_count(&first).await?, 1);
                    assert_eq!(raw_balance(&first, &wallet).await?, "0");
                    assert!(trace.0.lock().unwrap().is_empty());
                    Err(RollbackOther.into())
                })
                .await;
            assert!(failed.unwrap_err().is::<RollbackOther>());
            assert!(!other.in_transaction());
            assert_eq!(first.transaction_scope().unwrap().id(), first_scope);
            assert_eq!(
                ledger_count(&first).await?,
                1,
                "connection A's SQL survives B rollback"
            );
            assert_eq!(
                user.balance_int().await?,
                10,
                "connection A's pending stage survives B rollback"
            );
            assert_eq!(raw_balance(&first, &wallet).await?, "0");
            assert!(trace.0.lock().unwrap().is_empty());
            Ok(())
        })
        .await?;

    assert_eq!(ledger_count(&first).await?, 1);
    assert_eq!(raw_balance(&first, &wallet).await?, "10");
    assert_eq!(user.balance_int().await?, 10);
    assert_eq!(
        laravel::resolve::<BookkeeperService>()
            .await?
            .amount(&wallet)
            .await?,
        "10"
    );
    assert_eq!(
        *trace.0.lock().unwrap(),
        vec![
            Observed::Transaction {
                id: transaction_id.unwrap(),
                wallet: wallet_id,
                kind: TransactionType::Deposit
            },
            Observed::Balance {
                wallet: wallet_id,
                balance: "10".into()
            },
        ]
    );
    Ok(())
}
