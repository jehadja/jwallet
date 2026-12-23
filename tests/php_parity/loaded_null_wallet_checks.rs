//! Loaded-null native relations reject before lookup or materialization.
use crate::support::{buyers::BuyerFactory, users::UserFactory};
use jwallet::{
    Error, ErrorKind,
    cast::{CastService, ModelView},
    identifier::{IdentifierFactory, IdentifierFactoryService, IdentifierSequence},
    models::{Wallet, WalletOwner, WalletTarget},
};
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicUsize, Ordering},
};
struct Identifiers {
    base: IdentifierFactory,
    calls: AtomicUsize,
}
impl IdentifierFactoryService for Identifiers {
    fn generate(&self) -> Result<String, Error> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        self.base.generate()
    }
}
fn app() -> laravel::Application {
    crate::support::app_builder()
        .with_services(|s| {
            s.singleton(async |s| {
                Ok(Identifiers {
                    base: IdentifierFactory::new(
                        s.resolve::<dyn jwallet::clock::ClockService>().await?,
                        s.resolve::<IdentifierSequence>().await?,
                    ),
                    calls: AtomicUsize::new(0),
                })
            });
            s.singleton_as(async |s| {
                Ok(s.resolve::<Identifiers>().await? as Arc<dyn IdentifierFactoryService>)
            });
        })
        .create()
}
fn queries() -> Arc<Mutex<Vec<String>>> {
    let seen = Arc::new(Mutex::new(Vec::new()));
    let capture = seen.clone();
    laravel::db::listen(move |query| capture.lock().unwrap().push(query.sql.to_string()));
    seen
}
fn rejected(result: Result<Arc<Wallet>, Error>) -> Error {
    match result {
        Err(e) => e,
        Ok(_) => panic!("loaded-null relation was queried or resurrected"),
    }
}
#[laravel::test(app=app)]
async fn native_user_loaded_null_rejects_nonsaving_cast_without_query_uuid_or_replacement(
    _app: laravel::Application,
) {
    let user = UserFactory::create().await.unwrap();
    let view = ModelView::borrowed_model(&user);
    view.set_wallet_relation(None::<Arc<Wallet>>).unwrap();
    assert!(view.wallet_relation_loaded().unwrap());
    let ids = laravel::resolve::<Identifiers>().await.unwrap();
    let before = ids.calls.load(Ordering::SeqCst);
    let observed = queries();
    let actual = rejected(
        CastService
            .get_wallet(WalletTarget::Holder(&user), false)
            .await,
    );
    assert_eq!(actual.kind(), ErrorKind::Type);
    assert_eq!(actual.code(), "0");
    assert_eq!(actual.origin(), jwallet::ErrorOrigin::External);
    assert!(observed.lock().unwrap().is_empty());
    assert_eq!(ids.calls.load(Ordering::SeqCst), before);
    assert!(view.wallet_relation_loaded().unwrap());
    assert!(user.holder_ref().get_cached_wallet().is_none());
}
#[laravel::test(app=app)]
async fn native_buyer_loaded_null_rejects_saving_cast_without_query_uuid_or_save(
    _app: laravel::Application,
) {
    let buyer = BuyerFactory::create().await.unwrap();
    let view = ModelView::borrowed_model(&buyer);
    view.set_wallet_relation(None::<Arc<Wallet>>).unwrap();
    let ids = laravel::resolve::<Identifiers>().await.unwrap();
    let before = ids.calls.load(Ordering::SeqCst);
    let observed = queries();
    let actual = rejected(
        CastService
            .get_wallet(WalletTarget::Holder(&buyer), true)
            .await,
    );
    assert_eq!(actual.kind(), ErrorKind::Type);
    assert_eq!(actual.code(), "0");
    assert_eq!(actual.origin(), jwallet::ErrorOrigin::External);
    assert!(observed.lock().unwrap().is_empty());
    assert_eq!(ids.calls.load(Ordering::SeqCst), before);
    assert!(view.wallet_relation_loaded().unwrap());
    assert!(buyer.holder_ref().get_cached_wallet().is_none());
}
#[laravel::test(app=app)]
async fn existing_sql_wallet_is_not_resurrected_after_explicit_loaded_null(
    _app: laravel::Application,
) {
    let buyer = BuyerFactory::create().await.unwrap();
    let wallet = CastService
        .get_wallet(WalletTarget::Holder(&buyer), true)
        .await
        .unwrap();
    assert!(wallet.exists());
    let view = ModelView::borrowed_model(&buyer);
    view.set_wallet_relation(None::<Arc<Wallet>>).unwrap();
    let ids = laravel::resolve::<Identifiers>().await.unwrap();
    let before = ids.calls.load(Ordering::SeqCst);
    let observed = queries();
    let actual = rejected(
        CastService
            .get_wallet(WalletTarget::Holder(&buyer), true)
            .await,
    );
    assert_eq!(actual.kind(), ErrorKind::Type);
    assert_eq!(actual.code(), "0");
    assert_eq!(actual.origin(), jwallet::ErrorOrigin::External);
    assert!(observed.lock().unwrap().is_empty());
    assert_eq!(ids.calls.load(Ordering::SeqCst), before);
    assert!(buyer.holder_ref().get_cached_wallet().is_none());
}
#[laravel::test(app=app)]
async fn actual_wallet_model_shortcut_ignores_its_nested_loaded_null_wallet_relation(
    _app: laravel::Application,
) {
    let user = UserFactory::create().await.unwrap();
    let wallet = CastService
        .get_wallet(WalletTarget::Holder(&user), true)
        .await
        .unwrap();
    let view = ModelView::owned_wallet(wallet.clone());
    view.set_wallet_relation(None::<Arc<Wallet>>).unwrap();
    let ids = laravel::resolve::<Identifiers>().await.unwrap();
    let before = ids.calls.load(Ordering::SeqCst);
    let observed = queries();
    for save in [false, true] {
        let selected = CastService
            .get_wallet(WalletTarget::Wallet(wallet.as_ref()), save)
            .await
            .unwrap();
        assert!(Arc::ptr_eq(
            selected.record_state().unwrap(),
            wallet.record_state().unwrap()
        ));
    }
    assert!(observed.lock().unwrap().is_empty());
    assert_eq!(ids.calls.load(Ordering::SeqCst), before);
    assert!(view.wallet_relation_loaded().unwrap());
}
