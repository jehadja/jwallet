//! The original cache owner, selected relation parent, callback model and retained holder are distinct.
use crate::support::{
    user_dynamic::{UserDynamic, UserDynamicFactory},
    users::{User, UserFactory},
};
use jwallet::{
    Error, ErrorKind,
    cast::{CastService, ModelInput, ModelView, WalletCast},
    models::{HolderRef, Wallet, WalletOwner},
    wallet::WalletService,
};
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicUsize, Ordering},
};
#[derive(Default)]
struct Policy {
    original: Mutex<Option<i64>>,
    parent: Mutex<Option<Arc<User>>>,
    later: Mutex<Option<Arc<User>>>,
    fallback: Mutex<Option<Arc<UserDynamic>>>,
    holder_calls: AtomicUsize,
    model_calls: AtomicUsize,
    second_error: Mutex<Option<Error>>,
}
#[async_trait::async_trait]
impl WalletCast for Policy {
    async fn get_holder<'a>(&'a self, input: ModelInput<'a>) -> Result<ModelView<'a>, Error> {
        if let Some(user) = input.owner_any().downcast_ref::<User>()
            && Some(user.key()) == *self.original.lock().unwrap()
        {
            let call = self.holder_calls.fetch_add(1, Ordering::SeqCst);
            if call == 1
                && let Some(e) = self.second_error.lock().unwrap().clone()
            {
                return Err(e);
            }
            let owner = if call == 0 {
                self.parent.lock().unwrap().clone()
            } else {
                self.later.lock().unwrap().clone()
            }
            .expect("selected native holder");
            return Ok(ModelView::owned_model(owner));
        }
        CastService.get_holder(input).await
    }
    fn get_model<'a>(&'a self, input: ModelInput<'a>) -> Result<ModelView<'a>, Error> {
        if let Some(user) = input.owner_any().downcast_ref::<User>()
            && self
                .parent
                .lock()
                .unwrap()
                .as_ref()
                .is_some_and(|p| p.key() == user.key())
        {
            self.model_calls.fetch_add(1, Ordering::SeqCst);
            return Ok(ModelView::owned_model(
                self.fallback.lock().unwrap().clone().unwrap(),
            ));
        }
        input.into_model()
    }
}
fn app() -> laravel::Application {
    crate::support::app_builder()
        .with_services(|s| {
            s.singleton(async |_| Ok(Policy::default()));
            s.singleton_as(async |s| Ok(s.resolve::<Policy>().await? as Arc<dyn WalletCast>));
        })
        .create()
}
struct Fixture {
    original: User,
    parent: Arc<User>,
    later: Arc<User>,
    fallback: Arc<UserDynamic>,
    policy: Arc<Policy>,
    stored: Option<Arc<Wallet>>,
}
async fn fixture(found: bool, callback_exists: bool) -> Fixture {
    let original = UserFactory::create().await.unwrap();
    let parent = Arc::new(UserFactory::create().await.unwrap());
    let later = Arc::new(UserFactory::create().await.unwrap());
    let fallback = Arc::new(UserDynamicFactory::create().await.unwrap());
    let stored = if found {
        parent.deposit(40).await.unwrap();
        Some(parent.wallet().await.unwrap())
    } else {
        None
    };
    WalletOwner::holder_ref(fallback.as_ref()).mark_exists(callback_exists);
    let policy: Arc<Policy> = laravel::resolve::<Policy>().await.unwrap().into();
    *policy.original.lock().unwrap() = Some(original.key());
    *policy.parent.lock().unwrap() = Some(parent.clone());
    *policy.later.lock().unwrap() = Some(later.clone());
    *policy.fallback.lock().unwrap() = Some(fallback.clone());
    Fixture {
        original,
        parent,
        later,
        fallback,
        policy,
        stored,
    }
}
#[laravel::test(app=app)]
async fn selected_parent_existing_wallet_uses_fresh_outer_holder_selection(
    _app: laravel::Application,
) {
    let f = fixture(true, true).await;
    let w = f.original.wallet().await.unwrap();
    assert!(w.exists());
    assert_eq!(w.key(), f.stored.as_ref().unwrap().key());
    let holder = w.holder().await.unwrap().unwrap();
    assert!(holder.as_any().is::<User>());
    assert_eq!(
        holder.model_key(),
        Some(jwallet::state::WalletKey::Integer(f.later.key()))
    );
    assert_eq!(f.policy.holder_calls.load(Ordering::SeqCst), 2);
    assert_eq!(f.policy.model_calls.load(Ordering::SeqCst), 0);
    assert!(Arc::ptr_eq(&w, &f.original.wallet().await.unwrap()));
}
#[laravel::test(app=app)]
async fn missing_parent_keeps_parent_foreign_keys_and_callback_model_defaults(
    _app: laravel::Application,
) {
    let f = fixture(false, true).await;
    let w = f.original.wallet().await.unwrap();
    assert!(!w.exists());
    assert_eq!(
        w.holder_key(),
        Some(jwallet::state::WalletKey::Integer(f.parent.key()))
    );
    assert_eq!(
        w.holder_type(),
        WalletOwner::holder_ref(f.parent.as_ref()).kind
    );
    assert_eq!(w.slug(), format!("default-{}", f.fallback.email()));
    let holder = w.holder().await.unwrap().unwrap();
    assert!(holder.as_any().is::<UserDynamic>());
    assert_eq!(
        holder.model_key(),
        Some(jwallet::state::WalletKey::Integer(f.fallback.key()))
    );
    assert_eq!(f.policy.holder_calls.load(Ordering::SeqCst), 1);
    assert_eq!(f.policy.model_calls.load(Ordering::SeqCst), 1);
}
#[laravel::test(app=app)]
async fn assigned_key_without_callback_existence_skips_preload_and_uses_outer_holder(
    _app: laravel::Application,
) {
    let f = fixture(false, false).await;
    let w = f.original.wallet().await.unwrap();
    assert_eq!(w.slug(), format!("default-{}", f.fallback.email()));
    assert_eq!(
        w.holder_key(),
        Some(jwallet::state::WalletKey::Integer(f.parent.key()))
    );
    let holder = w.holder().await.unwrap().unwrap();
    assert!(holder.as_any().is::<User>());
    assert_eq!(
        holder.model_key(),
        Some(jwallet::state::WalletKey::Integer(f.later.key()))
    );
    assert_eq!(f.policy.holder_calls.load(Ordering::SeqCst), 2);
}
#[laravel::test(app=app)]
async fn outer_attachment_error_retains_the_already_loaded_relation_cache(
    _app: laravel::Application,
) {
    let f = fixture(true, true).await;
    let e = Error::runtime("outer holder attachment");
    *f.policy.second_error.lock().unwrap() = Some(e.clone());
    let actual = match f.original.wallet().await {
        Err(e) => e,
        Ok(_) => panic!("second selected holder error must propagate"),
    };
    assert!(actual.same_instance(&e));
    let cache = WalletOwner::holder_ref(&f.original)
        .get_cached_wallet()
        .expect("the actual relation was loaded before accessor attachment");
    assert_eq!(cache.key(), f.stored.as_ref().unwrap().key());
    assert!(!cache.relation_loaded("holder"));
    *f.policy.second_error.lock().unwrap() = None;
    let w = f.original.wallet().await.unwrap();
    assert!(Arc::ptr_eq(&w, &cache));
    assert_eq!(
        w.holder().await.unwrap().unwrap().model_key(),
        Some(jwallet::state::WalletKey::Integer(f.later.key()))
    );
}
#[laravel::test(app=app)]
async fn unsaved_parents_do_not_share_a_persisted_orphan_wallet(_app: laravel::Application) {
    let service = laravel::resolve::<WalletService>().await.unwrap();
    let first = HolderRef::unsaved("pending-native-parent");
    let one = service.wallet_for_owner(&first).await.unwrap();
    one.save().await.unwrap();
    assert!(one.exists());
    assert_eq!(one.holder_key(), None);
    let second = HolderRef::unsaved("pending-native-parent");
    let two = service.wallet_for_owner(&second).await.unwrap();
    assert!(!two.exists());
    assert_eq!(two.key(), None);
    assert_ne!(one.uuid(), two.uuid());
}
#[laravel::test(app=app)]
async fn loaded_null_stays_the_earliest_error_without_selected_callbacks(
    _app: laravel::Application,
) {
    let f = fixture(false, true).await;
    WalletOwner::holder_ref(&f.original).set_wallet_relation(None);
    let e = match f.original.wallet().await {
        Err(e) => e,
        Ok(_) => panic!("loaded-null must reject"),
    };
    assert_eq!(e.kind(), ErrorKind::Type);
    assert_eq!(f.policy.holder_calls.load(Ordering::SeqCst), 0);
    assert_eq!(f.policy.model_calls.load(Ordering::SeqCst), 0);
}
