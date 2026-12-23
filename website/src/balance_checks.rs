//! Financial consistency across independent applications and native transactions.
use crate::models::{User, register_loaders};
use jwallet::{
    Error, NumberInput,
    bookkeeper::BookkeeperService,
    records::Attributes,
    repository::{WalletBalanceRepository, WalletParticipant, WalletRepository},
    wallet::WalletService,
};
use std::sync::Arc;

type TestResult<T = ()> = Result<T, Box<dyn std::error::Error + Send + Sync>>;

async fn setup() -> TestResult {
    jwallet::create_tables().await?;
    let db = laravel::db::default_connection()?;
    db.query("CREATE TABLE users (id INTEGER PRIMARY KEY, name TEXT NOT NULL)")
        .statement()
        .await?;
    db.query("INSERT INTO users VALUES (1,'A')")
        .statement()
        .await?;
    Ok(())
}

async fn verify(expected: &str) -> TestResult {
    let wallet = laravel::resolve::<WalletService>().await?;
    let user = User::find(1).await?.unwrap();
    let account = wallet.wallet_for_owner(&user).await?;
    assert_eq!(account.available_balance().await?, expected);
    assert_eq!(
        jwallet::persistence::read_balance(&account).await?,
        expected
    );
    assert_eq!(wallet.balance(&user).await?, expected);
    Ok(())
}

struct ScratchFile(std::path::PathBuf);
impl ScratchFile {
    fn application(&self) -> laravel::Application {
        crate::app::configure()
            .with_env("DATABASE_URL", format!("sqlite://{}", self.0.display()))
            .create()
    }
}

impl Drop for ScratchFile {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

fn scratch_database() -> TestResult<ScratchFile> {
    let path = std::env::temp_dir().join(format!(
        "jwallet-ledger-{}-{}.sqlite",
        std::process::id(),
        laravel::str::uuid()
    ));
    std::fs::File::create_new(&path)?;
    Ok(ScratchFile(path))
}

#[tokio::test]
async fn independent_memory_caches_cannot_overwrite_a_committed_balance() -> TestResult {
    let scratch = scratch_database()?;
    let application = || scratch.application();
    let a = application();
    let b = application();
    a.boot().await?;
    b.boot().await?;
    for (app, phase) in [(&a, 0), (&b, 1), (&a, 2), (&b, 3), (&a, 4), (&b, 5)] {
        app.scope(async || -> TestResult {
            if phase == 0 {
                setup().await?;
            }
            if phase < 2 {
                register_loaders().await?;
            }
            let user = User::find(1).await?.unwrap();
            let wallet = laravel::resolve::<WalletService>().await?;
            match phase {
                0 => {
                    wallet.deposit(&user, "100", None, true).await?;
                }
                1 => verify("100").await?,
                2 => {
                    wallet.deposit(&user, "10", None, true).await?;
                }
                3 => {
                    wallet.deposit(&user, "5", None, true).await?;
                    verify("115").await?;
                }
                4 => {
                    verify("115").await?;
                    wallet.withdraw(&user, "110", None, true).await?;
                }
                _ => {
                    let failed = wallet
                        .withdraw(&user, "10", None, true)
                        .await
                        .err()
                        .unwrap();
                    assert_eq!(failed.kind(), jwallet::ErrorKind::InsufficientFunds);
                    verify("5").await?;
                }
            }
            Ok(())
        })
        .await?;
    }
    Ok(())
}

// Evict at the exact boundary between the real SQL write and cache publication.
struct Evict;
#[async_trait::async_trait]
impl WalletBalanceRepository for Evict {
    async fn update_participants(
        &self,
        participants: &[WalletParticipant],
        values: Vec<(i64, NumberInput)>,
        columns: Vec<(i64, Attributes)>,
    ) -> Result<u64, Error> {
        let count = WalletRepository
            .update_participants(participants, values, columns)
            .await?;
        let cache = laravel::resolve::<BookkeeperService>()
            .await
            .map_err(Error::from_framework_transport)?;
        for (_, w) in participants {
            cache.forget(w).await?;
        }
        Ok(count)
    }
    async fn update_balances(
        &self,
        v: Vec<(i64, NumberInput)>,
        c: Vec<(i64, Attributes)>,
    ) -> Result<u64, Error> {
        WalletRepository.update_balances(v, c).await
    }
}

#[tokio::test]
async fn native_commit_publishes_the_computed_total_once_even_after_eviction() -> TestResult {
    let app = crate::app::configure()
        .with_services(|s| {
            s.singleton_as(async |_| Ok(Arc::new(Evict) as Arc<dyn WalletBalanceRepository>));
        })
        .create();
    app.boot().await?;
    app.scope(async || -> TestResult {
        setup().await?;
        register_loaders().await?;
        let user = User::find(1).await?.unwrap();
        let wallet = laravel::resolve::<WalletService>().await?;
        wallet.deposit(&user, "100", None, true).await?;
        let account = wallet.wallet_for_owner(&user).await?;
        let cache = laravel::resolve::<BookkeeperService>().await?;
        assert_eq!(cache.amount(&account).await?, "100");
        laravel::db::transaction(async |_| {
            wallet
                .deposit(&user, "5", None, true)
                .await
                .map_err(laravel::Error::from)?;
            Ok(())
        })
        .await?;
        assert_eq!(cache.amount(&account).await?, "105");
        verify("105").await?;
        wallet.deposit(&user, "1", None, true).await?;
        verify("106").await
    })
    .await
}

#[tokio::test]
async fn two_refunds_share_one_merchants_remaining_credit() -> TestResult {
    use crate::models::Item;
    use jwallet::{cast::WalletCast, models::WalletTarget, payment::PaymentService};

    let scratch = scratch_database()?;
    let application = || scratch.application();
    let a = application();
    let b = application();
    a.boot().await?;
    b.boot().await?;
    a.scope(async || -> TestResult {
        setup().await?;
        register_loaders().await?;
        let db = laravel::db::default_connection()?;
        db.query("INSERT INTO users VALUES (2,'B')")
            .statement()
            .await?;
        db.query("CREATE TABLE items (id INTEGER PRIMARY KEY, price TEXT NOT NULL)")
            .statement()
            .await?;
        db.query("INSERT INTO items VALUES (3,'80')")
            .statement()
            .await?;
        let item = Item::find(3).await?.unwrap();
        let payments = laravel::resolve::<PaymentService>().await?;
        let wallet = laravel::resolve::<WalletService>().await?;
        for id in [1, 2] {
            let buyer = User::find(id).await?.unwrap();
            wallet.deposit(&buyer, "80", None, true).await?;
            payments.pay(&buyer, &item, false).await?;
        }
        let merchant = laravel::resolve::<dyn WalletCast>()
            .await?
            .get_wallet(WalletTarget::Holder(&item), true)
            .await?;
        merchant.withdraw(60, None, true).await?;
        assert_eq!(merchant.balance_int().await?, 100);
        Ok(())
    })
    .await?;
    b.scope(async || register_loaders().await).await?;
    let start = tokio::sync::Barrier::new(2);
    let submit = async |id| -> TestResult<bool> {
        let buyer = User::find(id).await?.unwrap();
        let item = Item::find(3).await?.unwrap();
        let merchant = laravel::resolve::<dyn WalletCast>()
            .await?
            .get_wallet(WalletTarget::Holder(&item), true)
            .await?;
        assert_eq!(merchant.balance_int().await?, 100);
        let payments = laravel::resolve::<PaymentService>().await?;
        start.wait().await;
        let outcome = payments.refund(&buyer, &item, false, false).await;
        if let Err(error) = &outcome {
            assert!(!error.sql_commit_acknowledged());
        }
        Ok(matches!(outcome, Ok(true)))
    };
    let (first, second) = tokio::join!(
        a.scope(async || submit(1).await),
        b.scope(async || submit(2).await)
    );
    assert_ne!(first?, second?);
    let restart = application();
    restart.boot().await?;
    restart
        .scope(async || -> TestResult {
            register_loaders().await?;
            let item = Item::find(3).await?.unwrap();
            let merchant = laravel::resolve::<dyn WalletCast>()
                .await?
                .get_wallet(WalletTarget::Holder(&item), true)
                .await?;
            assert_eq!(merchant.balance_int().await?, 20);
            assert_eq!(merchant.available_balance().await?, "20");
            let wallet = laravel::resolve::<WalletService>().await?;
            let mut balances = Vec::new();
            for id in [1, 2] {
                let buyer = User::find(id).await?.unwrap();
                let account = wallet.wallet_for_owner(&buyer).await?;
                assert_eq!(account.balance().await?, account.available_balance().await?);
                balances.push(account.balance_int().await?);
            }
            balances.sort();
            assert_eq!(balances, [0, 80]);
            let db = laravel::db::default_connection()?;
            assert_eq!(
                db.query("SELECT COUNT(*) FROM transfers WHERE status = 'refund'")
                    .select_as::<i64>()
                    .await?,
                [1]
            );
            Ok(())
        })
        .await
}

#[tokio::test]
async fn concurrent_retry_of_one_operation_survives_restart() -> TestResult {
    let scratch = scratch_database()?;
    let application = || scratch.application();
    let a = application();
    let b = application();
    a.boot().await?;
    b.boot().await?;
    a.scope(async || -> TestResult {
        setup().await?;
        register_loaders().await?;
        laravel::db::default_connection()?
            .query("INSERT INTO users VALUES (2,'B')")
            .statement()
            .await?;
        let wallet = laravel::resolve::<WalletService>().await?;
        for (id, amount) in [(1, "100"), (2, "1")] {
            wallet
                .deposit(&User::find(id).await?.unwrap(), amount, None, true)
                .await?;
        }
        Ok(())
    })
    .await?;
    b.scope(async || register_loaders().await).await?;
    let operation = laravel::str::uuid();
    let start = tokio::sync::Barrier::new(2);
    let submit = async |race: bool| -> TestResult<bool> {
        let wallet = laravel::resolve::<WalletService>().await?;
        let sender = wallet
            .wallet_for_owner(&User::find(1).await?.unwrap())
            .await?;
        let receiver = wallet
            .wallet_for_owner(&User::find(2).await?.unwrap())
            .await?;
        if race {
            start.wait().await;
        }
        match wallet
            .transfer_once(&sender, &receiver, 30, operation, None)
            .await
        {
            Ok(receipt) => assert_eq!(receipt.uuid(), operation.to_string()),
            Err(error) if race && !error.sql_commit_acknowledged() => return Ok(false),
            Err(error) => return Err(error.into()),
        }
        if !race {
            for (account, expected) in [(&sender, "70"), (&receiver, "31")] {
                assert_eq!(account.balance().await?, expected);
                assert_eq!(account.available_balance().await?, expected);
            }
            let db = laravel::db::default_connection()?;
            assert_eq!(
                db.query("SELECT COUNT(*) FROM transfers")
                    .select_as::<i64>()
                    .await?,
                [1]
            );
            assert_eq!(
                db.query("SELECT COUNT(*) FROM transactions")
                    .select_as::<i64>()
                    .await?,
                [4]
            );
        }
        Ok(true)
    };
    let (first, second) = tokio::join!(
        a.scope(async || submit(true).await),
        b.scope(async || submit(true).await)
    );
    let (first, second) = (first?, second?);
    assert!(first || second);
    let restart = application();
    restart.boot().await?;
    restart
        .scope(async || -> TestResult {
            register_loaders().await?;
            assert!(submit(false).await?);
            Ok(())
        })
        .await
}
