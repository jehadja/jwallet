//! SOURCE-ONLY proposed controls until the async query API is installed.
//! Actual selected relation owners, query construction phase and refresh sync target.
use crate::support::users::{User, UserFactory};
use jwallet::{
    Error,
    cast::{CastService, ModelInput, ModelView, WalletCast},
    config::WalletTables,
    models::{Transaction, Wallet, WalletTarget},
    state::WalletKey,
    wallet::WalletService,
};
use std::sync::{Arc, Mutex};

#[derive(Default)]
struct Cast {
    actor_wallet: Mutex<Option<WalletKey>>,
    actor_owner: Mutex<Option<i64>>,
    selected_holder: Mutex<Option<Arc<User>>>,
    selected_wallet: Mutex<Option<Arc<Wallet>>>,
    holder_calls: Mutex<Vec<Option<WalletKey>>>,
    wallet_calls: Mutex<Vec<(Option<WalletKey>, bool)>>,
    failure: Mutex<Option<Error>>,
}
#[async_trait::async_trait]
impl WalletCast for Cast {
    async fn get_holder<'a>(&'a self, input: ModelInput<'a>) -> Result<ModelView<'a>, Error> {
        let key = if let Some(wallet) = input.owner_any().downcast_ref::<Wallet>() {
            wallet.key()
        } else if let Some(owner) = input.owner_any().downcast_ref::<User>() {
            Some(WalletKey::Integer(owner.key()))
        } else {
            return CastService.get_holder(input).await;
        };
        self.holder_calls.lock().unwrap().push(key.clone());
        let matches = if input.owner_any().is::<Wallet>() {
            key == *self.actor_wallet.lock().unwrap()
        } else {
            key == self.actor_owner.lock().unwrap().map(WalletKey::Integer)
        };
        if matches && let Some(owner) = self.selected_holder.lock().unwrap().clone() {
            return Ok(ModelView::owned_model(owner));
        }
        CastService.get_holder(input).await
    }
    async fn get_wallet(&self, target: WalletTarget<'_>, save: bool) -> Result<Arc<Wallet>, Error> {
        if let WalletTarget::Wallet(wallet) = target {
            self.wallet_calls.lock().unwrap().push((wallet.key(), save));
            if !save && wallet.key() == *self.actor_wallet.lock().unwrap() {
                if let Some(error) = self.failure.lock().unwrap().clone() {
                    return Err(error);
                }
                if let Some(selected) = self.selected_wallet.lock().unwrap().clone() {
                    return Ok(selected);
                }
            }
        }
        CastService.get_wallet(target, save).await
    }
}
fn app() -> laravel::Application {
    crate::support::app_builder()
        .with_services(|s| {
            s.singleton(async |_| Ok(Cast::default()));
            s.singleton_as(async |s| Ok(s.resolve::<Cast>().await? as Arc<dyn WalletCast>));
        })
        .create()
}
fn id(key: Option<WalletKey>) -> i64 {
    match key {
        Some(WalletKey::Integer(id)) => id,
        other => panic!("actual SQL integer key: {other:?}"),
    }
}
async fn fixture() -> (User, Arc<User>, Arc<Wallet>, Arc<Wallet>, Arc<Cast>) {
    let a = UserFactory::create().await.unwrap();
    a.deposit(10).await.unwrap();
    let a_wallet = a.wallet().await.unwrap();
    let b = Arc::new(UserFactory::create().await.unwrap());
    b.deposit(20).await.unwrap();
    b.deposit(30).await.unwrap();
    let b_wallet = b.wallet().await.unwrap();
    let cast = laravel::resolve::<Cast>().await.unwrap();
    *cast.actor_wallet.lock().unwrap() = a_wallet.key();
    *cast.actor_owner.lock().unwrap() = Some(a.key());
    cast.holder_calls.lock().unwrap().clear();
    cast.wallet_calls.lock().unwrap().clear();
    (a, b, a_wallet, b_wallet, cast.into())
}
fn assert_selected_rows(rows: &[Arc<Transaction>], b: &User) {
    assert_eq!(rows.len(), 2);
    assert!(
        rows.iter()
            .all(|row| row.payable_key() == Some(WalletKey::Integer(b.key())))
    );
    let mut amounts: Vec<_> = rows.iter().map(|row| row.amount()).collect();
    amounts.sort();
    assert_eq!(amounts, ["20", "30"]);
}
async fn balance(wallet: &Wallet) -> String {
    let t = laravel::resolve::<WalletTables>().await.unwrap();
    laravel::db::table(t.physical(&t.wallet))
        .filter(laravel::db::col("id").eq(id(wallet.key())))
        .value::<String>("balance")
        .await
        .unwrap()
        .unwrap()
}
fn actual_error<T>(value: Result<T, Error>) -> Error {
    match value {
        Err(error) => error,
        Ok(_) => panic!("selected query construction must fail"),
    }
}

#[laravel::test(app = app)]
async fn payable_history_selects_holder_before_returning_the_owned_query(
    _app: laravel::Application,
) {
    let (a, b, wallet, _, cast) = fixture().await;
    *cast.selected_holder.lock().unwrap() = Some(b.clone());
    let query = wallet.transactions().await.unwrap();
    assert_eq!(*cast.holder_calls.lock().unwrap(), [wallet.key()]);
    *cast.selected_holder.lock().unwrap() = None;
    assert_selected_rows(&query.get().await.unwrap(), &b);
    assert_eq!(
        cast.holder_calls.lock().unwrap().len(),
        1,
        "query execution cannot defer the original actor callback"
    );
    *cast.selected_holder.lock().unwrap() = Some(b.clone());
    let query = laravel::resolve::<WalletService>()
        .await
        .unwrap()
        .transactions(&a)
        .await
        .unwrap();
    assert_eq!(
        cast.holder_calls.lock().unwrap().last(),
        Some(&Some(WalletKey::Integer(a.key())))
    );
    *cast.selected_holder.lock().unwrap() = None;
    assert_selected_rows(&query.get().await.unwrap(), &b);
}

#[laravel::test(app = app)]
async fn wallet_history_uses_false_cast_and_reports_its_error_at_construction(
    _app: laravel::Application,
) {
    let (_, b, a_wallet, b_wallet, cast) = fixture().await;
    *cast.selected_wallet.lock().unwrap() = Some(b_wallet);
    let query = a_wallet.wallet_transactions().await.unwrap();
    assert_eq!(
        *cast.wallet_calls.lock().unwrap(),
        [(a_wallet.key(), false)]
    );
    *cast.selected_wallet.lock().unwrap() = None;
    assert_selected_rows(&query.get().await.unwrap(), &b);
    assert_eq!(cast.wallet_calls.lock().unwrap().len(), 1);
    let failure = Error::runtime("actual selected ledger query failure");
    *cast.failure.lock().unwrap() = Some(failure.clone());
    let error = actual_error(a_wallet.wallet_transactions().await);
    assert!(error.same_instance(&failure));
}

#[laravel::test(app = app)]
async fn refresh_uses_selected_balance_and_ledger_but_syncs_the_original_wallet(
    _app: laravel::Application,
) {
    let (_, _, a, b, cast) = fixture().await;
    let t = laravel::resolve::<WalletTables>().await.unwrap();
    assert_eq!(
        laravel::db::table(t.physical(&t.wallet))
            .filter(laravel::db::col("id").eq(id(b.key())))
            .update(laravel::db::values! {balance: "5"})
            .await
            .unwrap(),
        1
    );
    laravel::resolve::<jwallet::bookkeeper::BookkeeperService>()
        .await
        .unwrap()
        .sync(&b, "5")
        .await
        .unwrap();
    *cast.selected_wallet.lock().unwrap() = Some(b.clone());
    cast.wallet_calls.lock().unwrap().clear();
    assert!(a.refresh_balance().await.unwrap());
    assert_eq!(
        balance(&a).await,
        "50",
        "Regulator.sync receives the original actor, using selected ledger total50"
    );
    assert_eq!(
        balance(&b).await,
        "5",
        "the selected wallet supplies reads, not the sync target"
    );
    assert_eq!(
        *cast.wallet_calls.lock().unwrap(),
        [(a.key(), true), (a.key(), false), (a.key(), false)]
    );
    assert_eq!(
        laravel::db::table(t.physical(&t.transaction))
            .count()
            .await
            .unwrap(),
        3
    );
}
