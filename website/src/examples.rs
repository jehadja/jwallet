use crate::models::{Item, User};
use jwallet::{
    ErrorKind,
    models::WalletTarget,
    payment::PaymentService,
    purchase::{PurchaseQuery, PurchaseQueryHandler},
    wallet::WalletService,
};
use serde_json::{Value, json};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error + Send + Sync>>;

#[derive(Clone, Copy)]
pub enum Example {
    Wallet,
    Decimal,
    Transfer,
    Purchase,
    Decline,
}

impl Example {
    pub fn from_name(name: &str) -> Option<Self> {
        Some(match name {
            "wallet" => Self::Wallet,
            "decimal" => Self::Decimal,
            "transfer" => Self::Transfer,
            "purchase" => Self::Purchase,
            "decline" => Self::Decline,
            _ => return None,
        })
    }

    // Limit work for this public example. Keep the amount as text at every boundary.
    pub fn accepts(self, value: &str) -> bool {
        if !(1..=36).contains(&value.len())
            || value.starts_with('0')
            || !value.bytes().all(|c| c.is_ascii_digit())
        {
            return false;
        }
        let key = (value.len(), value);
        match self {
            Self::Transfer => key >= (2, "40"),
            Self::Purchase => key >= (3, "100"),
            Self::Decline => key <= (3, "100"),
            _ => true,
        }
    }
}

pub async fn run(example: Example, amount: &str) -> Result<Value> {
    // Each invocation has its own container, memory cache and SQLite connection.
    let sandbox = crate::app::configure().create();
    sandbox.boot().await?;
    sandbox.scope(async || execute(example, amount).await).await
}

async fn execute(example: Example, amount: &str) -> Result<Value> {
    let db = laravel::db::default_connection()?;
    db.query("PRAGMA foreign_keys = ON").statement().await?;
    jwallet::create_tables().await?;
    db.query("CREATE TABLE users (id INTEGER PRIMARY KEY, name TEXT NOT NULL)")
        .statement()
        .await?;
    db.query("INSERT INTO users VALUES (1, 'Sam'), (2, 'Dana')")
        .statement()
        .await?;
    crate::models::register_loaders().await?;
    let user = User::find(1).await?.ok_or("missing user")?;
    let wallet = laravel::resolve::<WalletService>().await?;
    let mut steps = vec![];
    let mut record = async |action: &str| -> Result<()> {
        let balance = wallet.balance(&user).await?;
        steps.push(json!({"action":action,"balance":balance}));
        Ok(())
    };
    record("Opening balance").await?;
    wallet.deposit(&user, amount, None, true).await?;
    record("Deposit").await?;
    match example {
        Example::Wallet => {
            wallet.withdraw(&user, "1", None, true).await?;
            record("Withdraw 1").await?;
            wallet.force_withdraw(&user, "200", None, true).await?;
            record("Force withdraw 200").await?;
        }
        Example::Decimal => {
            wallet.deposit_float(&user, "1.37", None, true).await?;
            record("Deposit 1.37").await?;
        }
        Example::Transfer => {
            let recipient = User::find(2).await?.ok_or("missing recipient")?;
            wallet
                .transfer(
                    WalletTarget::Holder(&user),
                    WalletTarget::Holder(&recipient),
                    "40",
                    None,
                )
                .await?;
            record("Transfer 40").await?;
        }
        Example::Decline => {
            match wallet.withdraw(&user, "101", None, true).await {
                Err(e)
                    if e.kind() == ErrorKind::InsufficientFunds && !e.sql_commit_acknowledged() => {
                }
                Err(e) => return Err(e.into()),
                Ok(_) => return Err("unexpected withdrawal".into()),
            }
            record("Insufficient funds").await?;
        }
        Example::Purchase => {
            db.query("CREATE TABLE items (id INTEGER PRIMARY KEY, price TEXT NOT NULL)")
                .statement()
                .await?;
            db.query("INSERT INTO items VALUES (2, '100')")
                .statement()
                .await?;
            let item = Item::find(2).await?.ok_or("missing product")?;
            let payments = laravel::resolve::<PaymentService>().await?;
            let orders = laravel::resolve::<PurchaseQueryHandler>().await?;
            let order = || PurchaseQuery::create(&user, &item, false, None);
            payments.pay(&user, &item, false).await?;
            if orders.one(order()).await?.is_none() {
                return Err("missing purchase".into());
            }
            record("Purchase for 100").await?;
            if !payments.refund(&user, &item, false, false).await?
                || orders.one(order()).await?.is_some()
            {
                return Err("incomplete refund".into());
            }
            record("Refund 100").await?;
        }
    }
    let rows = db
        .query("SELECT balance FROM wallets ORDER BY holder_id")
        .select_as::<String>()
        .await?;
    let entries = db
        .query("SELECT COUNT(*) FROM transactions WHERE confirmed = 1")
        .select_as::<i64>()
        .await?;
    let balance = wallet.balance(&user).await?;
    if rows.first() != Some(&balance) {
        return Err("persisted balance does not match".into());
    }
    Ok(
        json!({"steps": steps, "stored":balance, "formatted":wallet.balance_float(&user).await?,
        "recipient": rows.get(1), "entries":entries.first()}),
    )
}
