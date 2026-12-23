//! Real, separate SQLite connections catch writes escaping the selected transaction.
use jwallet::{
    Error,
    config::WalletDatabaseConfig,
    database::DatabaseService,
    models::{HolderRef, ModelOwner, PayableModel, PayableModelResolver, Transaction, Wallet},
    records::{
        self, AttributeValue as A, RecordSeed, TransactionRecordFactory, TransactionRecordState,
        WalletRecordFactory, WalletRecordState,
    },
    state::WalletKey,
};
use laravel::db::{self, values};
use laravel::model::model;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

#[model(table = "route_owners", connection = "ledger")]
struct RouteOwnerRecord {
    pub id: i64,
    pub name: String,
}
struct RouteOwner {
    record: RouteOwnerRecord,
    holder: HolderRef,
}
impl ModelOwner for RouteOwner {
    fn model_object(&self) -> Option<&jwallet::cast::ModelObject> {
        Some(self)
    }
    fn holder_ref(&self) -> &HolderRef {
        &self.holder
    }
    fn model_key(&self) -> Option<WalletKey> {
        Some(WalletKey::Integer(self.record.id))
    }
}
struct RouteOwnerResolver;
#[async_trait::async_trait]
impl PayableModelResolver for RouteOwnerResolver {
    async fn load(
        &self,
        kind: &str,
        key: &WalletKey,
    ) -> Result<Option<Arc<dyn PayableModel>>, Error> {
        if kind != "route-owner" {
            return Err(Error::from_parts(
                jwallet::ErrorKind::ModelNotRegistered,
                "No native route owner adapter is registered",
                "0",
                jwallet::ErrorOrigin::Infrastructure,
                None,
            ));
        }
        let WalletKey::Integer(key) = key else {
            return Ok(None);
        };
        Ok(RouteOwnerRecord::find(*key)
            .await
            .map_err(Error::from_framework_transport)?
            .map(|record| {
                let holder = HolderRef::new("route-owner", WalletKey::Integer(record.id));
                Arc::new(RouteOwner { record, holder }) as Arc<dyn PayableModel>
            }))
    }
}

struct RoutedWalletFactory;
impl WalletRecordFactory for RoutedWalletFactory {
    fn route(&self) -> records::RecordRoute {
        records::RecordRoute {
            model_identity: None,
            table: None,
            connection: Some("ledger".into()),
        }
    }
    fn make(&self, state: Arc<WalletRecordState>) -> Result<Arc<dyn records::WalletRecord>, Error> {
        let mut seed = state.snapshot();
        seed.connection = Some("ledger".into());
        state.replace_seed(seed);
        Ok(Arc::new(records::BaseWalletRecord::from_state(state)))
    }
}
struct RoutedTransactionFactory;
impl TransactionRecordFactory for RoutedTransactionFactory {
    fn route(&self) -> records::RecordRoute {
        records::RecordRoute {
            model_identity: None,
            table: Some("routed_transactions".into()),
            connection: Some("ledger".into()),
        }
    }
    fn make(
        &self,
        state: Arc<TransactionRecordState>,
    ) -> Result<Arc<dyn records::TransactionRecord>, Error> {
        let mut seed = state.snapshot();
        seed.connection = Some("ledger".into());
        seed.table = Some("routed_transactions".into());
        state.replace_seed(seed);
        Ok(Arc::new(records::BaseTransactionRecord::from_state(state)))
    }
}
struct RoutedTransferFactory;
impl records::TransferRecordFactory for RoutedTransferFactory {
    fn route(&self) -> records::RecordRoute {
        records::RecordRoute {
            model_identity: None,
            table: Some("routed_transfers".into()),
            connection: Some("ledger".into()),
        }
    }
    fn make(
        &self,
        state: Arc<records::TransferRecordState>,
    ) -> Result<Arc<dyn records::TransferRecord>, Error> {
        let mut seed = state.snapshot();
        seed.table = Some("routed_transfers".into());
        seed.connection = Some("ledger".into());
        state.replace_seed(seed);
        Ok(Arc::new(records::BaseTransferRecord::from_state(state)))
    }
}
fn application() -> laravel::Application {
    with_transaction_factory(Arc::new(RoutedTransactionFactory))
}

fn split_ledger() -> laravel::Application {
    with_transaction_factory(Arc::new(records::BaseTransactionRecordFactory))
}

fn with_transaction_factory(
    transaction: Arc<dyn TransactionRecordFactory>,
) -> laravel::Application {
    laravel::Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_envs([
            ("DB_CONNECTION", "sqlite"),
            ("DATABASE_URL", "sqlite::memory:"),
            ("DB_MAX_CONNECTIONS", "1"),
        ])
        .with_providers(|providers| {
            providers.add(jwallet::JwalletServiceProvider);
            providers.add(crate::support::models::TestFixtureProvider);
        })
        .with_config(|config, _| {
            let connection = config
                .database
                .connections
                .get(&config.database.default)
                .unwrap()
                .clone();
            config.database.add_connection("ledger", connection);
        })
        .with_services(move |services| {
            services.singleton_as(async |_| {
                Ok(Arc::new(RouteOwnerResolver) as Arc<dyn PayableModelResolver>)
            });
            services.singleton_as(async |_| {
                Ok(Arc::new(RoutedTransferFactory) as Arc<dyn records::TransferRecordFactory>)
            });
            services.instance(WalletDatabaseConfig {
                connection: Some("ledger".into()),
            });
            services.instance(records::ConfiguredRecordFactories::new(
                Arc::new(RoutedWalletFactory),
                transaction.clone(),
                Arc::new(RoutedTransferFactory),
            ));
            services.singleton_as(async |_| {
                Ok(Arc::new(RoutedWalletFactory) as Arc<dyn WalletRecordFactory>)
            });
            services.instance_as(transaction.clone());
        })
        .create()
}
async fn fixture() -> Arc<Wallet> {
    use laravel::db::sqlx::AssertSqlSafe;
    let default = db::default_connection().unwrap();
    let ledger = db::connection("ledger").unwrap();
    let tables = jwallet::persistence::tables();
    ledger
        .schema()
        .create("route_owners", |table| {
            table.big_integer("id").primary();
            table.string("name");
        })
        .await
        .unwrap();
    ledger
        .table("route_owners")
        .insert(values! {id:1,name:"actual ledger owner"})
        .await
        .unwrap();
    let owner = RouteOwnerRecord::find(1)
        .await
        .unwrap()
        .expect("real ledger holder row");
    assert_eq!(owner.name, "actual ledger owner");
    // Copy actual native DDL, never rows or expected fixture values.
    for name in [&tables.wallet, &tables.transaction, &tables.transfer] {
        let name = tables.physical(name);
        let sql = default
            .query("SELECT sql FROM sqlite_master WHERE type = 'table' AND name = ?")
            .bind(name)
            .scalar::<String>()
            .await
            .unwrap()
            .unwrap();
        ledger.query(AssertSqlSafe(sql)).statement().await.unwrap();
    }
    let original = tables.physical(&tables.transaction);
    let sql = default
        .query("SELECT sql FROM sqlite_master WHERE type = 'table' AND name = ?")
        .bind(original.clone())
        .scalar::<String>()
        .await
        .unwrap()
        .unwrap();
    let sql = sql.replacen(
        &format!("`{original}`"),
        &format!("`{}`", tables.physical("routed_transactions")),
        1,
    );
    ledger.query(AssertSqlSafe(sql)).statement().await.unwrap();
    let original = tables.physical(&tables.transfer);
    let sql = default
        .query("SELECT sql FROM sqlite_master WHERE type = 'table' AND name = ?")
        .bind(original.clone())
        .scalar::<String>()
        .await
        .unwrap()
        .unwrap();
    let sql = sql
        .replacen(
            &format!("`{original}`"),
            &format!("`{}`", tables.physical("routed_transfers")),
            1,
        )
        .replace(
            &format!("`{}`", tables.physical(&tables.transaction)),
            &format!("`{}`", tables.physical("routed_transactions")),
        );
    ledger.query(AssertSqlSafe(sql)).statement().await.unwrap();
    for (connection, balance) in [(&default, "900"), (&ledger, "100")] {
        connection
            .table(tables.physical(&tables.wallet))
            .insert(values! {
                id:1,holder_type:"route-owner",holder_id:1,name:"Original",slug:"default",
                uuid:"019b0000-0000-7000-8000-000000000001",balance:balance,decimal_places:2
            })
            .await
            .unwrap();
    }
    let attributes = vec![
        ("id".into(), A::Integer(1)),
        ("holder_type".into(), A::Text("route-owner".into())),
        ("holder_id".into(), A::Integer(1)),
        ("name".into(), A::Text("Original".into())),
        ("slug".into(), A::Text("default".into())),
        (
            "uuid".into(),
            A::Text("019b0000-0000-7000-8000-000000000001".into()),
        ),
        ("balance".into(), A::Text("100".into())),
        ("decimal_places".into(), A::Integer(2)),
    ];
    jwallet::persistence::wallet_from_seed(RecordSeed {
        table: Some(tables.wallet),
        connection: Some("ledger".into()),
        key: Some(WalletKey::Integer(1)),
        exists: true,
        original: attributes.clone(),
        attributes,
    })
    .await
    .unwrap()
}
async fn balance(connection: &str) -> String {
    db::connection(connection)
        .unwrap()
        .table(jwallet::persistence::physical(
            &jwallet::persistence::wallet_table(),
        ))
        .filter(db::col("id").eq(1))
        .select(["balance"])
        .first::<String>()
        .await
        .unwrap()
        .unwrap()
}
#[laravel::test(app=application)]
async fn failed_ledger_transaction_never_writes_the_default_connection(_app: laravel::Application) {
    let wallet = fixture().await;
    let reached = AtomicBool::new(false);
    let result = laravel::resolve::<DatabaseService>()
        .await
        .unwrap()
        .transaction(async || {
            wallet.deposit(7, None, true).await?;
            assert_eq!(wallet.balance().await?, "107");
            reached.store(true, Ordering::SeqCst);
            Err::<bool, _>(Error::runtime("rollback routed deposit"))
        })
        .await;
    assert!(result.is_err());
    assert!(
        reached.load(Ordering::SeqCst),
        "rollback follows a completed real routed deposit, not a holder setup error"
    );
    assert_eq!(balance("sqlite").await, "900");
    assert_eq!(balance("ledger").await, "100");
    for name in ["sqlite", "ledger"] {
        let connection = db::connection(name).unwrap();
        assert_eq!(
            connection
                .table(jwallet::persistence::physical(
                    &jwallet::persistence::transaction_table()
                ))
                .count()
                .await
                .unwrap(),
            0
        );
    }
    assert_eq!(
        db::connection("ledger")
            .unwrap()
            .table(jwallet::persistence::physical("routed_transactions"))
            .count()
            .await
            .unwrap(),
        0
    );
}
#[laravel::test(app=application)]
async fn transaction_factory_selects_table_before_insert_and_wallet_save_keeps_route(
    _app: laravel::Application,
) {
    let wallet = fixture().await;
    let transaction = wallet.deposit(7, None, true).await.unwrap();
    assert_eq!(
        db::connection("ledger")
            .unwrap()
            .table(jwallet::persistence::physical("routed_transactions"))
            .count()
            .await
            .unwrap(),
        1
    );
    assert_eq!(
        db::default_connection()
            .unwrap()
            .table(jwallet::persistence::physical(
                &jwallet::persistence::transaction_table()
            ))
            .count()
            .await
            .unwrap(),
        0
    );
    assert_eq!(transaction.get_table(), "routed_transactions");
    assert_eq!(
        transaction
            .record_state()
            .unwrap()
            .configured_connection()
            .as_deref(),
        Some("ledger")
    );
    wallet.set_name("Routed").unwrap();
    wallet.save().await.unwrap();
    assert_eq!(balance("sqlite").await, "900");
    assert_eq!(balance("ledger").await, "107");
    let loaded = Transaction::query().first().await.unwrap().unwrap();
    assert_eq!(loaded.amount(), "7");
    assert_eq!(loaded.get_table(), "routed_transactions");
    assert_eq!(
        jwallet::persistence::read_balance(&wallet).await.unwrap(),
        "107"
    );
}

#[laravel::test(app=application)]
async fn transfer_factory_routes_both_legs_and_the_link_before_insert(_app: laravel::Application) {
    let wallet = fixture().await;
    let transfer = wallet
        .force_transfer(jwallet::models::WalletTarget::Wallet(&wallet), 3, None)
        .await
        .unwrap();
    assert_eq!(
        db::connection("ledger")
            .unwrap()
            .table(jwallet::persistence::physical("routed_transfers"))
            .count()
            .await
            .unwrap(),
        1
    );
    assert_eq!(
        db::connection("ledger")
            .unwrap()
            .table(jwallet::persistence::physical("routed_transactions"))
            .count()
            .await
            .unwrap(),
        2
    );
    assert_eq!(transfer.get_table(), "routed_transfers");
    assert_eq!(
        transfer
            .record_state()
            .unwrap()
            .configured_connection()
            .as_deref(),
        Some("ledger")
    );
    assert_eq!(balance("sqlite").await, "900");
    assert_eq!(balance("ledger").await, "100");
    assert_eq!(
        db::default_connection()
            .unwrap()
            .table(jwallet::persistence::physical(
                &jwallet::persistence::transfer_table()
            ))
            .count()
            .await
            .unwrap(),
        0
    );
}

#[laravel::test(app=split_ledger)]
async fn transaction_factory_cannot_write_outside_the_wallet_commit(_app: laravel::Application) {
    let wallet = fixture().await;
    let result = wallet.deposit(7, None, true).await;
    let rows = db::default_connection()
        .unwrap()
        .table(jwallet::persistence::physical(
            &jwallet::persistence::transaction_table(),
        ))
        .count()
        .await
        .unwrap();
    assert_eq!(
        (rows, balance("ledger").await, balance("sqlite").await),
        (0, "100".into(), "900".into())
    );
    let error = result.err().expect("split deposit must be rejected");
    assert_eq!(
        error.previous().unwrap().kind(),
        jwallet::ErrorKind::ConnectionMismatch
    );
}

#[laravel::test(app=application)]
async fn purchase_projection_uses_the_transfer_transaction_and_rolls_back(
    _app: laravel::Application,
) {
    use jwallet::transfer::{PurchaseRepository, SqlPurchaseRepository};
    use laravel::db::sqlx::AssertSqlSafe;
    let wallet = fixture().await;
    let ledger = db::connection("ledger").unwrap();
    let default = db::default_connection().unwrap();
    let tables = jwallet::persistence::tables();
    let purchases = tables.physical(&tables.purchase);
    let ddl = default
        .query("SELECT sql FROM sqlite_master WHERE type = 'table' AND name = ?")
        .bind(purchases.clone())
        .scalar::<String>()
        .await
        .unwrap()
        .unwrap()
        .replace(
            &format!("`{}`", tables.physical(&tables.transfer)),
            &format!("`{}`", tables.physical("routed_transfers")),
        );
    ledger.query(AssertSqlSafe(ddl)).statement().await.unwrap();
    // SQLite stores the unique index separately from CREATE TABLE.
    let index = default.query("SELECT sql FROM sqlite_master WHERE type = 'index' AND tbl_name = ? AND sql LIKE 'CREATE UNIQUE INDEX%'")
        .bind(purchases.clone()).scalar::<String>().await.unwrap().unwrap();
    ledger
        .query(AssertSqlSafe(index))
        .statement()
        .await
        .unwrap();
    let transfer = wallet
        .force_transfer(jwallet::models::WalletTarget::Wallet(&wallet), 3, None)
        .await
        .unwrap();
    let result = laravel::resolve::<DatabaseService>()
        .await
        .unwrap()
        .transaction(async || {
            SqlPurchaseRepository
                .sync_by_transfers(std::slice::from_ref(&transfer))
                .await?;
            assert_eq!(ledger.table(purchases.clone()).count().await.unwrap(), 1);
            assert_eq!(default.table(purchases.clone()).count().await.unwrap(), 0);
            Ok(false)
        })
        .await;
    assert!(!result.unwrap());
    assert_eq!(ledger.table(purchases.clone()).count().await.unwrap(), 0);
    assert_eq!(default.table(purchases).count().await.unwrap(), 0);
}
