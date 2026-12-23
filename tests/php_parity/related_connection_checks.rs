//! Related prototypes inherit a parent's named connection unless explicitly configured.
//! These isolated two-database routing controls use SQLite independently of matrix profiles.
use jwallet::{
    Error,
    config::WalletTables,
    models::{Transaction, Transfer},
    records::{self, AttributeValue as A, RecordRoute, RecordSeed, WalletRecordFactory},
    state::WalletKey,
};
use std::sync::Arc;
fn builder() -> laravel::foundation::ApplicationBuilder {
    laravel::Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_envs([
            ("DB_CONNECTION", "sqlite"),
            ("DATABASE_URL", "sqlite::memory:"),
            ("DB_MAX_CONNECTIONS", "1"),
        ])
        .with_providers(|p| {
            p.add(jwallet::JwalletServiceProvider);
            p.add(crate::support::models::TestFixtureProvider);
        })
        .with_config(|c, _| {
            let connection = c
                .database
                .connections
                .get(&c.database.default)
                .unwrap()
                .clone();
            c.database.add_connection("related", connection);
        })
}
fn app() -> laravel::Application {
    builder().create()
}
struct ExplicitWallet;
impl WalletRecordFactory for ExplicitWallet {
    fn route(&self) -> RecordRoute {
        RecordRoute {
            connection: Some("sqlite".into()),
            ..RecordRoute::default()
        }
    }
    fn make(
        &self,
        s: Arc<records::WalletRecordState>,
    ) -> Result<Arc<dyn records::WalletRecord>, Error> {
        Ok(Arc::new(records::BaseWalletRecord::from_state(s)))
    }
}
fn explicit_app() -> laravel::Application {
    builder()
        .with_services(|s| {
            s.singleton_as(async |_| Ok(Arc::new(ExplicitWallet) as Arc<dyn WalletRecordFactory>));
        })
        .create()
}
async fn seed() {
    use laravel::db::values;
    let tables = laravel::resolve::<WalletTables>().await.unwrap();
    laravel::db::using_connection("related", async {
        jwallet::create_tables().await.unwrap();
    })
    .await;
    for (connection, name, amount) in [
        ("sqlite", "global wallet", "5"),
        ("related", "named wallet", "25"),
    ] {
        let c = laravel::db::connection(connection).unwrap();
        c.table(tables.physical(&tables.wallet)).insert(values!{id:1_i64,holder_type:"related-owner",holder_id:1_i64,name:name,slug:"default",uuid:"018bcfe5-6800-7000-8000-000000000411",balance:amount,decimal_places:2_i64}).await.unwrap();
        c.table(tables.physical(&tables.transaction)).insert(values!{id:1_i64,wallet_id:1_i64,payable_type:"related-owner",payable_id:1_i64,type:"deposit",amount:amount,confirmed:true,uuid:"018bcfe5-6800-7000-8000-000000000412"}).await.unwrap();
    }
}
fn transaction() -> Transaction {
    let attrs = vec![("wallet_id".into(), A::Integer(1))];
    Transaction::from_record(Arc::new(records::BaseTransactionRecord::from_state(
        Arc::new(records::TransactionRecordState::from_seed(RecordSeed {
            connection: Some("related".into()),
            attributes: attrs,
            ..RecordSeed::empty()
        })),
    )))
}
fn transfer() -> Transfer {
    let attrs = ["from_id", "to_id", "deposit_id", "withdraw_id"]
        .into_iter()
        .map(|k| (k.into(), A::Integer(1)))
        .collect();
    Transfer::from_record(Arc::new(records::BaseTransferRecord::from_state(Arc::new(
        records::TransferRecordState::from_seed(RecordSeed {
            connection: Some("related".into()),
            attributes: attrs,
            ..RecordSeed::empty()
        }),
    ))))
}
#[laravel::test(app=app)]
async fn transaction_related_wallet_inherits_and_retains_the_parent_connection(
    _app: laravel::Application,
) {
    seed().await;
    let wallet = transaction().wallet().await.unwrap().unwrap();
    assert_eq!(wallet.name(), "named wallet");
    assert_eq!(wallet.key(), Some(WalletKey::Integer(1)));
    assert_eq!(
        wallet.record_state().unwrap().configured_connection(),
        Some("related".into())
    );
    wallet.set_name("named edit").unwrap();
    wallet.save().await.unwrap();
    let fresh = jwallet::persistence::find_wallet_by_id(Some(&WalletKey::Integer(1)))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(fresh.name(), "global wallet");
}
#[laravel::test(app=explicit_app)]
async fn explicit_related_connection_wins_over_the_parent_fallback(_app: laravel::Application) {
    seed().await;
    let factories = laravel::resolve::<records::ConfiguredRecordFactories>()
        .await
        .unwrap();
    factories.set_wallet_factory(Arc::new(ExplicitWallet));
    assert_eq!(
        factories.wallet_factory().route().connection,
        Some("sqlite".into())
    );
    let wallet = transaction().wallet().await.unwrap().unwrap();
    assert_eq!(wallet.name(), "global wallet");
    assert_eq!(
        wallet.record_state().unwrap().configured_connection(),
        Some("sqlite".into())
    );
}
#[laravel::test(app=app)]
async fn transfer_wallet_and_transaction_relations_inherit_parent_connection(
    _app: laravel::Application,
) {
    seed().await;
    let t = transfer();
    assert_eq!(
        t.from_wallet().await.unwrap().unwrap().name(),
        "named wallet"
    );
    assert_eq!(t.to_wallet().await.unwrap().unwrap().name(), "named wallet");
    for tx in [
        t.deposit().await.unwrap().unwrap(),
        t.withdraw().await.unwrap().unwrap(),
    ] {
        assert_eq!(tx.amount(), "25");
        assert_eq!(
            tx.record_state().unwrap().configured_connection(),
            Some("related".into())
        );
        assert_eq!(tx.wallet().await.unwrap().unwrap().name(), "named wallet");
    }
}
