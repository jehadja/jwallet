//! Actual native SDK transaction boundaries, independently of DatabaseService ownership.
use crate::support::users::UserFactory;
use jwallet::{Error, models::Wallet, projector::WalletBatchProjector, records::Attributes};
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};

#[derive(Default)]
struct Projector {
    calls: AtomicUsize,
}
#[async_trait::async_trait]
impl WalletBatchProjector for Projector {
    async fn project(
        &self,
        _balances: &[(i64, String)],
        _wallets: &[(i64, Arc<Wallet>)],
    ) -> Result<Vec<(i64, Attributes)>, Error> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        Ok(vec![])
    }
}
fn app() -> laravel::Application {
    crate::support::app_builder()
        .with_services(|services| {
            services.singleton(async |_| Ok(Projector::default()));
            services.singleton_as(async |app| {
                Ok(app.resolve::<Projector>().await? as Arc<dyn WalletBatchProjector>)
            });
        })
        .create()
}
async fn raw_balance(wallet: &Wallet) -> String {
    #[derive(laravel::db::FromRow)]
    struct Row {
        balance: String,
    }
    laravel::db::table(jwallet::persistence::physical(&wallet.get_table()))
        .filter(laravel::db::col("id").eq(match wallet.key().unwrap() {
            jwallet::state::WalletKey::Integer(id) => id,
            _ => panic!("persisted wallet id"),
        }))
        .get::<Row>()
        .await
        .unwrap()
        .pop()
        .unwrap()
        .balance
}
#[laravel::test(app=app)]
async fn native_outer_transaction_defers_balance_sql_and_projects_once(_app: laravel::Application) {
    let user = UserFactory::create().await.unwrap();
    let wallet = user.wallet().await.unwrap();
    wallet.save_or_fail().await.unwrap();
    let projector = laravel::resolve::<Projector>().await.unwrap();
    laravel::db::transaction(async |_tx| {
        user.deposit(10).await?;
        assert_eq!(user.balance_int().await?, 10);
        assert_eq!(
            raw_balance(&wallet).await,
            "0",
            "native outer callback must precede balance SQL"
        );
        user.deposit(20).await?;
        assert_eq!(user.balance_int().await?, 30);
        assert_eq!(raw_balance(&wallet).await, "0");
        assert_eq!(projector.calls.load(Ordering::SeqCst), 0);
        Ok(())
    })
    .await
    .unwrap();
    assert_eq!(raw_balance(&wallet).await, "30");
    assert_eq!(user.balance_int().await.unwrap(), 30);
    assert_eq!(projector.calls.load(Ordering::SeqCst), 1);
}
#[laravel::test(app=app)]
async fn manually_begun_native_transaction_also_projects_before_its_commit(
    _app: laravel::Application,
) {
    let user = UserFactory::create().await.unwrap();
    let wallet = user.wallet().await.unwrap();
    wallet.save_or_fail().await.unwrap();
    let projector = laravel::resolve::<Projector>().await.unwrap();
    let mut tx = laravel::db::begin().await.unwrap();
    tx.scope(async |_tx| {
        user.deposit(17).await?;
        assert_eq!(user.balance_int().await?, 17);
        assert_eq!(raw_balance(&wallet).await, "0");
        assert_eq!(projector.calls.load(Ordering::SeqCst), 0);
        Ok(())
    })
    .await
    .unwrap();
    tx.commit().await.unwrap();
    assert_eq!(raw_balance(&wallet).await, "17");
    assert_eq!(user.balance_int().await.unwrap(), 17);
    assert_eq!(projector.calls.load(Ordering::SeqCst), 1);
}
