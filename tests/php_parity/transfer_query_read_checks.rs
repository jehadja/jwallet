//! Transfer history reads retain relation predicates, soft-delete scope and configured records.
use crate::support::{
    models::{TestTransfer, TestTransferFactory},
    users::UserFactory,
};
use jwallet::{
    Error,
    config::WalletTables,
    models::Transfer,
    records::{self, RecordRoute, TransferRecordFactory},
    state::WalletKey,
    transfer::TransferStatus,
};
use std::sync::Arc;
fn key(value: Option<WalletKey>) -> i64 {
    match value {
        Some(WalletKey::Integer(value)) => value,
        other => panic!("integer SQL key required: {other:?}"),
    }
}
async fn history() -> (Vec<Arc<Transfer>>, i64, i64) {
    let a = UserFactory::create().await.unwrap();
    let b = UserFactory::create().await.unwrap();
    let c = UserFactory::create().await.unwrap();
    a.deposit(100).await.unwrap();
    c.deposit(100).await.unwrap();
    let rows = vec![
        a.transfer(&c, 1).await.unwrap(),
        a.transfer(&b, 1).await.unwrap(),
        c.transfer(&b, 1).await.unwrap(),
        a.transfer(&b, 1).await.unwrap(),
        a.transfer(&b, 1).await.unwrap(),
    ];
    let tables = laravel::resolve::<WalletTables>().await.unwrap();
    for row in &rows {
        laravel::db::table(tables.physical(&tables.transfer))
            .filter(laravel::db::col("id").eq(key(row.key())))
            .update(laravel::db::values! {status: "paid"})
            .await
            .unwrap();
    }
    laravel::db::table(tables.physical(&tables.transfer))
        .filter(laravel::db::col("id").eq(key(rows[3].key())))
        .update(laravel::db::values! {status: "gift"})
        .await
        .unwrap();
    laravel::db::table(tables.physical(&tables.transfer))
        .filter(laravel::db::col("id").eq(key(rows[4].key())))
        .update(laravel::db::values! {deleted_at: laravel::now().timestamp()})
        .await
        .unwrap();
    let from = key(a.wallet().await.unwrap().key());
    let to = key(b.wallet().await.unwrap().key());
    (rows, from, to)
}
#[laravel::test(app=crate::support::create_app)]
async fn get_applies_from_to_status_and_soft_deleted_scope_with_configured_hydration(
    _app: laravel::Application,
) {
    let (rows, from, to) = history().await;
    let query = Transfer::query()
        .where_in_from_ids(&[Some(WalletKey::Integer(from))])
        .where_to_id(Some(WalletKey::Integer(to)))
        .where_status(TransferStatus::Paid);
    assert_eq!(query.count().await.unwrap(), 1);
    let found = query.get().await.unwrap();
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].key(), rows[1].key());
    assert!(found[0].record::<TestTransfer>().is_some());
    assert_eq!(found[0].status(), TransferStatus::Paid);
    assert!(found[0].deleted_at().is_none());
    assert!(!found[0].relation_loaded("from"));
}
#[laravel::test(app=crate::support::create_app)]
async fn first_uses_the_same_predicates_and_returns_none_for_an_empty_scope(
    _app: laravel::Application,
) {
    let (rows, from, to) = history().await;
    let query = Transfer::query()
        .where_in_from_ids(&[Some(WalletKey::Integer(from))])
        .where_to_id(Some(WalletKey::Integer(to)))
        .where_status(TransferStatus::Paid);
    assert_eq!(query.first().await.unwrap().unwrap().key(), rows[1].key());
    let empty = Transfer::query()
        .where_in_from_ids(&[])
        .where_status(TransferStatus::Paid);
    assert_eq!(empty.count().await.unwrap(), 0);
    assert!(empty.get().await.unwrap().is_empty());
    assert!(empty.first().await.unwrap().is_none());
}
fn routed_app() -> laravel::Application {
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
            c.database.add_connection("history", connection);
        })
        .create()
}
struct ExplicitFactory;
impl TransferRecordFactory for ExplicitFactory {
    fn route(&self) -> RecordRoute {
        RecordRoute {
            connection: Some("sqlite".into()),
            ..RecordRoute::default()
        }
    }
    fn make(
        &self,
        state: Arc<records::TransferRecordState>,
    ) -> Result<Arc<dyn records::TransferRecord>, Error> {
        TestTransferFactory.make(state)
    }
}
#[laravel::test(app=routed_app)]
async fn reads_inherit_parent_connection_unless_the_configured_factory_selects_one(
    _app: laravel::Application,
) {
    laravel::db::using_connection("history", async {
        jwallet::create_tables().await.unwrap();
    })
    .await;
    let tables = laravel::resolve::<WalletTables>().await.unwrap();
    for (connection, status) in [("sqlite", "gift"), ("history", "paid")] {
        let connection = laravel::db::connection(connection).unwrap();
        for (id, uuid) in [
            (1_i64, "018bcfe5-6800-7000-8000-000000000612"),
            (2_i64, "018bcfe5-6800-7000-8000-000000000613"),
        ] {
            connection.table(tables.physical(&tables.wallet))
                .insert(laravel::db::values!{id:id,holder_type:"history-owner",holder_id:id,name:"history",slug:"default",uuid:uuid,balance:"0"})
                .await.unwrap();
        }
        for (id, uuid) in [
            (1_i64, "018bcfe5-6800-7000-8000-000000000614"),
            (2_i64, "018bcfe5-6800-7000-8000-000000000615"),
        ] {
            connection.table(tables.physical(&tables.transaction))
                .insert(laravel::db::values!{id:id,payable_type:"history-owner",payable_id:id,wallet_id:id,type:"deposit",amount:"0",confirmed:true,uuid:uuid})
                .await.unwrap();
        }
        connection.table(tables.physical(&tables.transfer))
            .insert(laravel::db::values!{id:1_i64,from_id:1_i64,to_id:2_i64,deposit_id:1_i64,withdraw_id:2_i64,status:status,uuid:"018bcfe5-6800-7000-8000-000000000611"}).await.unwrap();
    }
    let query = Transfer::query().with_parent_connection(Some("history".into()));
    let inherited = query.first().await.unwrap().unwrap();
    assert_eq!(inherited.status(), TransferStatus::Paid);
    assert!(inherited.record::<TestTransfer>().is_some());
    assert_eq!(
        inherited.record_state().unwrap().configured_connection(),
        Some("history".into())
    );
    let factories = laravel::resolve::<records::ConfiguredRecordFactories>()
        .await
        .unwrap();
    factories.set_transfer_factory(Arc::new(ExplicitFactory));
    let explicit = query.get().await.unwrap();
    assert_eq!(explicit.len(), 1);
    assert_eq!(explicit[0].status(), TransferStatus::Gift);
    assert_eq!(
        explicit[0].record_state().unwrap().configured_connection(),
        Some("sqlite".into())
    );
}
