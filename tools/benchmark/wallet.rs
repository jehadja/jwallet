//! Small, correctness-checked comparison worker; run through run.py.
use jwallet::{
    math::MathService,
    models::{HolderRef, WalletOwner, WalletTarget},
    state::WalletKey,
    wallet::WalletService,
};
use serde_json::{Value, json};
use std::{error::Error, hint::black_box, time::Instant};

type Result<T> = std::result::Result<T, Box<dyn Error + Send + Sync>>;

struct Owner(HolderRef);
impl WalletOwner for Owner {
    fn model_object(&self) -> Option<&jwallet::cast::ModelObject> {
        Some(self)
    }
    fn owned_model(&self) -> Option<std::sync::Arc<dyn jwallet::models::PayableModel>> {
        Some(std::sync::Arc::new(Self(HolderRef::new(
            self.0.kind.clone(),
            self.0.key.clone()?,
        ))))
    }
    fn holder_ref(&self) -> &HolderRef {
        &self.0
    }
}

fn arithmetic(math: &MathService) -> Result<[String; 4]> {
    Ok([
        math.add("123456789012345678901234567890.125", "0.875", Some(3))?,
        math.mul("123456789.125", "1.075", Some(6))?,
        math.div("100", "3", Some(6))?,
        math.round("-12.345", 2)?,
    ])
}

async fn cycle(service: &WalletService, owners: &[Owner; 2], workload: &str) -> Result<()> {
    match workload {
        "deposit_withdraw" => {
            service.deposit(&owners[0], "100", None, true).await?;
            service.withdraw(&owners[0], "40", None, true).await?;
        }
        "transfer_pair" => {
            service
                .transfer(
                    WalletTarget::Holder(&owners[0]),
                    WalletTarget::Holder(&owners[1]),
                    "100",
                    None,
                )
                .await?;
            service
                .transfer(
                    WalletTarget::Holder(&owners[1]),
                    WalletTarget::Holder(&owners[0]),
                    "40",
                    None,
                )
                .await?;
        }
        _ => return Err("unknown wallet workload".into()),
    }
    Ok(())
}

async fn wallet(workload: &str, iterations: usize, warmup: usize) -> Result<Value> {
    let app = laravel::Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_envs([
            ("DB_CONNECTION", "sqlite"),
            ("DATABASE_URL", "sqlite::memory:"),
            ("DB_MAX_CONNECTIONS", "1"),
            ("CACHE_STORE", "memory"),
            ("OTEL_SDK_DISABLED", "true"),
        ])
        .with_providers(|providers| {
            providers.add(jwallet::JwalletServiceProvider);
        })
        .create();
    app.boot().await?;
    app.scope(async || -> Result<Value> {
        let connection = laravel::db::default_connection()?;
        connection.query("PRAGMA foreign_keys = ON").statement().await?;
        jwallet::create_tables().await?;
        connection.query("CREATE TABLE benchmark_users (id INTEGER PRIMARY KEY, name TEXT NOT NULL, email TEXT NOT NULL)").statement().await?;
        for id in [1_i64, 2] {
            laravel::db::table("benchmark_users")
                .insert(laravel::db::values! {id:id, name:"benchmark", email:"benchmark@example.test"})
                .await?;
        }
        let owners = [1, 2].map(|id| Owner(HolderRef::new("BenchmarkUser", WalletKey::Integer(id))));
        let service = laravel::resolve::<WalletService>().await?;
        for owner in &owners {
            service.deposit(owner, "100000000", None, true).await?;
        }
        for _ in 0..warmup {
            cycle(&service, &owners, workload).await?;
        }
        let start = Instant::now();
        for _ in 0..iterations {
            cycle(&service, &owners, workload).await?;
        }
        let elapsed_ns = start.elapsed().as_nanos();
        let balances = connection.query("SELECT CAST(balance AS TEXT) FROM wallets ORDER BY holder_id").select_as::<String>().await?;
        let api_balances = [service.balance(&owners[0]).await?, service.balance(&owners[1]).await?];
        let transactions = connection.query("SELECT wallet_id, type, CAST(amount AS TEXT), confirmed FROM transactions ORDER BY id").select_as::<(i64, String, String, bool)>().await?;
        let transfers = connection.query("SELECT from_id, to_id, withdraw_id, deposit_id, status, CAST(fee AS TEXT), CAST(discount AS TEXT) FROM transfers ORDER BY id").select_as::<(i64, i64, i64, i64, String, String, String)>().await?;
        let sqlite_version = connection.query("SELECT sqlite_version()").select_as::<String>().await?;
        let foreign_keys = connection.query("PRAGMA foreign_keys").select_as::<i64>().await?;
        let journal_mode = connection.query("PRAGMA journal_mode").select_as::<String>().await?;
        let synchronous = connection.query("PRAGMA synchronous").select_as::<i64>().await?;
        Ok(json!({
            "elapsed_ns":elapsed_ns,
            "snapshot":{"balances":balances,"api_balances":api_balances,"transactions":transactions,"transfers":transfers},
            "runtime":{"sqlite_version":sqlite_version[0],"foreign_keys":foreign_keys[0],"journal_mode":journal_mode[0],"synchronous":synchronous[0]}
        }))
    }).await
}

fn main() -> Result<()> {
    let args: Vec<_> = std::env::args().collect();
    if args.len() != 4 {
        return Err("usage: wallet_benchmark WORKLOAD ITERATIONS WARMUP".into());
    }
    let workload = &args[1];
    let iterations: usize = args[2].parse()?;
    let warmup: usize = args[3].parse()?;
    if iterations == 0 || iterations > 100_000 || warmup > 10_000 {
        return Err("benchmark loop count outside allowed bounds".into());
    }
    let result = if workload == "arithmetic" {
        let math = MathService::new(64);
        for _ in 0..warmup {
            black_box(arithmetic(&math)?);
        }
        let start = Instant::now();
        let mut last = None;
        for _ in 0..iterations {
            last = Some(black_box(arithmetic(&math)?));
        }
        json!({"elapsed_ns":start.elapsed().as_nanos(),"snapshot":last,"runtime":{}})
    } else {
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()?
            .block_on(wallet(workload, iterations, warmup))?
    };
    println!(
        "{}",
        json!({"implementation":"rust","workload":workload,"iterations":iterations,"warmup":warmup,"result":result})
    );
    Ok(())
}
