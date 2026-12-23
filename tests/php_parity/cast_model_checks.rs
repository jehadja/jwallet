//! Actual model views and configured casts, independent of Cart's original owner key.
use crate::support::{
    buyers::{Buyer, BuyerFactory},
    items::{ItemFactory, ItemMeta, ItemMetaFactory},
};
use jwallet::{
    Error, ErrorKind,
    cast::{CastService, ModelInput, ModelView, WalletCast},
    models::{Wallet, WalletTarget},
    state::WalletKey,
};
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicUsize, Ordering},
};
fn native_key(item: &ItemMeta) -> Result<Option<WalletKey>, Error> {
    Ok(Some(WalletKey::Integer(
        i64::try_from(item.record.id)
            .map_err(|_| Error::runtime("native key outside signed identity range"))?,
    )))
}
#[laravel::test(app=crate::support::create_app)]
async fn native_model_view_retains_actual_owner_and_reads_live_key(_app: laravel::Application) {
    let mut item = ItemMetaFactory::create("model-view", 12, 3).await.unwrap();
    let original = item.record.id;
    let cast = CastService;
    {
        let view = cast
            .get_model(ModelInput::native(&item, native_key))
            .unwrap();
        assert!(std::ptr::eq(
            view.owner_any().downcast_ref::<ItemMeta>().unwrap(),
            &item
        ));
        assert_eq!(
            view.key().unwrap(),
            Some(WalletKey::Integer(i64::try_from(original).unwrap()))
        );
    }
    item.record.id = original + 17;
    let view = cast
        .get_model(ModelInput::native(&item, native_key))
        .unwrap();
    assert_eq!(
        view.key().unwrap(),
        Some(WalletKey::Integer(i64::try_from(original + 17).unwrap()))
    );
}
#[test]
fn unbound_object_is_typed_error_and_owned_view_reads_retained_model() {
    struct Native(Mutex<Option<WalletKey>>);
    fn key(value: &Native) -> Result<Option<WalletKey>, Error> {
        Ok(value.0.lock().unwrap().clone())
    }
    let owner = Arc::new(Native(Mutex::new(Some(WalletKey::Text("007".into())))));
    let view = ModelView::owned(owner.clone(), key);
    assert!(std::ptr::eq(
        view.owner_any().downcast_ref::<Native>().unwrap(),
        owner.as_ref()
    ));
    assert_eq!(view.key().unwrap(), Some(WalletKey::Text("007".into())));
    *owner.0.lock().unwrap() = None;
    assert_eq!(view.key().unwrap(), None);
    let error = match CastService.get_model(ModelInput::unbound(&42_u64)) {
        Err(error) => error,
        Ok(_) => panic!("arbitrary object requires explicit native adapter"),
    };
    assert_eq!(error.kind(), ErrorKind::ModelNotRegistered);
}
#[derive(Default)]
struct Replacement {
    key: Mutex<Option<WalletKey>>,
}
fn replacement_key(value: &Replacement) -> Result<Option<WalletKey>, Error> {
    Ok(value.key.lock().unwrap().clone())
}
struct SelectedCast {
    replacement: Arc<Replacement>,
    calls: AtomicUsize,
    failure: Mutex<Option<Error>>,
    replace_buyer: std::sync::atomic::AtomicBool,
}
#[async_trait::async_trait]
impl WalletCast for SelectedCast {
    fn get_model<'a>(&'a self, input: ModelInput<'a>) -> Result<ModelView<'a>, Error> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        if let Some(error) = self.failure.lock().unwrap().clone() {
            return Err(error);
        }
        if input.owner_any().is::<Wallet>()
            || input.owner_any().is::<Buyer>() && !self.replace_buyer.load(Ordering::SeqCst)
        {
            return input.into_model();
        }
        Ok(ModelView::owned(self.replacement.clone(), replacement_key))
    }
    async fn get_wallet(&self, target: WalletTarget<'_>, save: bool) -> Result<Arc<Wallet>, Error> {
        CastService.get_wallet(target, save).await
    }
}
fn selected_app() -> laravel::Application {
    crate::support::app_builder()
        .with_services(|services| {
            services.singleton(async |_| {
                Ok(SelectedCast {
                    replacement: Arc::new(Replacement {
                        key: Mutex::new(Some(WalletKey::Integer(99))),
                    }),
                    calls: AtomicUsize::new(0),
                    failure: Mutex::new(None),
                    replace_buyer: std::sync::atomic::AtomicBool::new(false),
                })
            });
            services.singleton_as(async |app| {
                Ok(app.resolve::<SelectedCast>().await? as Arc<dyn WalletCast>)
            });
        })
        .create()
}
#[laravel::test(app=selected_app)]
async fn cart_groups_by_selected_model_key_but_original_product_class(_app: laravel::Application) {
    let first = ItemFactory::create("first", 10, 8).await.unwrap();
    let second = ItemFactory::create("second", 20, 8).await.unwrap();
    let other = ItemMetaFactory::create("other", 30, 8).await.unwrap();
    let selected = laravel::resolve::<SelectedCast>().await.unwrap();
    let configured: Arc<dyn WalletCast> =
        laravel::resolve::<dyn WalletCast>().await.unwrap().into();
    let concrete: Arc<SelectedCast> = laravel::resolve::<SelectedCast>().await.unwrap().into();
    let actual: Arc<dyn WalletCast> = concrete;
    assert!(Arc::ptr_eq(&configured, &actual));
    let view = configured.get_model(ModelInput::product(&first)).unwrap();
    assert_eq!(view.key().unwrap(), Some(WalletKey::Integer(99)));
    drop(view);
    selected.calls.store(0, Ordering::SeqCst);
    let cart = laravel::resolve::<jwallet::cart::Cart<'static>>()
        .await
        .unwrap()
        .with_item(&first, 2, None, None)
        .unwrap()
        .with_item(&second, 3, None, None)
        .unwrap();
    assert_eq!(
        cart.count(),
        1,
        "same original class and selected replacement model key group together"
    );
    assert_eq!(cart.get_quantity(&first).unwrap(), 5);
    let cart = cart.with_item(&other, 4, None, None).unwrap();
    assert_eq!(
        cart.count(),
        2,
        "the original product class remains part of identity"
    );
    assert_eq!(cart.get_quantity(&other).unwrap(), 4);
    *selected.replacement.key.lock().unwrap() = Some(WalletKey::Integer(100));
    assert_eq!(
        cart.get_quantity(&first).unwrap(),
        0,
        "selected model key is read live, not copied into its view"
    );
}
#[laravel::test(app=selected_app)]
async fn cart_propagates_same_configured_model_error(_app: laravel::Application) {
    let item = ItemFactory::create("failed", 10, 3).await.unwrap();
    let cart = laravel::resolve::<jwallet::cart::Cart<'static>>()
        .await
        .unwrap()
        .with_item(&item, 1, None, None)
        .unwrap();
    let expected = Error::runtime("configured actual getModel failure");
    *laravel::resolve::<SelectedCast>()
        .await
        .unwrap()
        .failure
        .lock()
        .unwrap() = Some(expected.clone());
    let error = match cart.with_item(&item, 1, None, None) {
        Err(error) => error,
        Ok(_) => panic!("configured getModel error must stop insertion"),
    };
    assert!(error.same_instance(&expected));
    let error = cart
        .get_quantity(&item)
        .expect_err("quantity propagates configured model failure");
    assert!(error.same_instance(&expected));
}
#[laravel::test(app=crate::support::create_app)]
async fn wallet_holder_cast_retains_actual_loaded_host_model(_app: laravel::Application) {
    let buyer = BuyerFactory::create().await.unwrap();
    buyer.deposit(10).await.unwrap();
    let wallet = buyer.wallet().await.unwrap();
    let expected = wallet.holder().await.unwrap().unwrap();
    let host = expected.as_any().downcast_ref::<Buyer>().unwrap();
    assert_eq!(host.record.id, buyer.record.id);
    let cast = laravel::resolve::<dyn WalletCast>().await.unwrap();
    let view = cast.get_holder(ModelInput::wallet(&wallet)).await.unwrap();
    let actual = view
        .owner_any()
        .downcast_ref::<Buyer>()
        .expect("getHolder returns loaded Buyer, not input Wallet");
    assert!(std::ptr::eq(actual, host));
}
#[laravel::test(app=selected_app)]
async fn holder_cast_passes_actual_holder_through_selected_model_method(
    _app: laravel::Application,
) {
    let buyer = BuyerFactory::create().await.unwrap();
    buyer.deposit(10).await.unwrap();
    let wallet = buyer.wallet().await.unwrap();
    assert!(
        wallet
            .holder()
            .await
            .unwrap()
            .unwrap()
            .as_any()
            .is::<Buyer>()
    );
    let selected = laravel::resolve::<SelectedCast>().await.unwrap();
    // Fund the real Buyer first; this control selects its key-only model view
    // only for the holder action under test, never as ledger-setup capability.
    selected.replace_buyer.store(true, Ordering::SeqCst);
    selected.calls.store(0, Ordering::SeqCst);
    let cast = laravel::resolve::<dyn WalletCast>().await.unwrap();
    let view = cast.get_holder(ModelInput::wallet(&wallet)).await.unwrap();
    assert_eq!(view.key().unwrap(), Some(WalletKey::Integer(99)));
    assert!(view.owner_any().is::<Replacement>());
    assert_eq!(selected.calls.load(Ordering::SeqCst), 1);
}

// Proposed additions. Real SQL models; get_wallet remains operational/direct until baseline.
struct FullCast {
    replacement: Mutex<Option<Arc<Wallet>>>,
    failure: Mutex<Option<Error>>,
    calls: AtomicUsize,
}
#[async_trait::async_trait]
impl WalletCast for FullCast {
    fn get_model<'a>(&'a self, input: ModelInput<'a>) -> Result<ModelView<'a>, Error> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        if let Some(error) = self.failure.lock().unwrap().clone() {
            return Err(error);
        }
        if let Some(wallet) = self.replacement.lock().unwrap().clone() {
            return Ok(ModelView::owned_wallet(wallet));
        }
        input.into_model()
    }
    // Intentionally use the trait's operational default get_wallet, not a bespoke override.
}
fn full_cast_app() -> laravel::Application {
    crate::support::app_builder()
        .with_services(|services| {
            services.singleton(async |_| {
                Ok(FullCast {
                    replacement: Mutex::new(None),
                    failure: Mutex::new(None),
                    calls: AtomicUsize::new(0),
                })
            });
            services.singleton_as(async |app| {
                Ok(app.resolve::<FullCast>().await? as Arc<dyn WalletCast>)
            });
        })
        .create()
}
#[laravel::test(app=full_cast_app)]
async fn get_wallet_uses_the_selected_actual_wallet_without_saving_original(
    _app: laravel::Application,
) {
    use jwallet::models::WalletOwner;
    let original = BuyerFactory::create().await.unwrap();
    let target = BuyerFactory::create().await.unwrap();
    assert!(
        original.model_object().is_some(),
        "real original host declares its native model adapter"
    );
    let original_wallet = original.wallet().await.unwrap();
    let replacement = target.wallet().await.unwrap();
    replacement.save_or_fail().await.unwrap();
    *laravel::resolve::<FullCast>()
        .await
        .unwrap()
        .replacement
        .lock()
        .unwrap() = Some(replacement.clone());
    let actual = laravel::resolve::<dyn WalletCast>()
        .await
        .unwrap()
        .get_wallet(WalletTarget::Holder(&original), false)
        .await
        .unwrap();
    assert!(
        Arc::ptr_eq(
            actual.record_state().unwrap(),
            replacement.record_state().unwrap()
        ),
        "selected model's actual backing wallet is returned"
    );
    assert!(!original_wallet.exists());
    assert_eq!(actual.key(), replacement.key());
}
#[laravel::test(app=full_cast_app)]
async fn get_wallet_saves_only_the_selected_pending_wallet(_app: laravel::Application) {
    let original = BuyerFactory::create().await.unwrap();
    let target = BuyerFactory::create().await.unwrap();
    let original_wallet = original.wallet().await.unwrap();
    let replacement = target.wallet().await.unwrap();
    assert!(!original_wallet.exists());
    assert!(!replacement.exists());
    *laravel::resolve::<FullCast>()
        .await
        .unwrap()
        .replacement
        .lock()
        .unwrap() = Some(replacement.clone());
    let cast = laravel::resolve::<dyn WalletCast>().await.unwrap();
    let actual = cast
        .get_wallet(WalletTarget::Holder(&original), true)
        .await
        .unwrap();
    assert!(Arc::ptr_eq(
        actual.record_state().unwrap(),
        replacement.record_state().unwrap()
    ));
    assert!(replacement.exists());
    assert!(!original_wallet.exists());
    let again = cast
        .get_wallet(WalletTarget::Holder(&original), true)
        .await
        .unwrap();
    assert_eq!(actual.key(), again.key());
    assert_eq!(
        laravel::db::table(jwallet::persistence::physical(
            &jwallet::persistence::wallet_table()
        ))
        .count()
        .await
        .unwrap(),
        1
    );
}
#[laravel::test(app=full_cast_app)]
async fn get_wallet_propagates_selected_model_error_before_any_wallet_write(
    _app: laravel::Application,
) {
    let owner = BuyerFactory::create().await.unwrap();
    let expected = Error::runtime("actual selected model failure");
    *laravel::resolve::<FullCast>()
        .await
        .unwrap()
        .failure
        .lock()
        .unwrap() = Some(expected.clone());
    let result = laravel::resolve::<dyn WalletCast>()
        .await
        .unwrap()
        .get_wallet(WalletTarget::Holder(&owner), true)
        .await;
    let error = match result {
        Err(error) => error,
        Ok(_) => panic!("selected getModel error must prevent wallet materialization"),
    };
    assert!(error.same_instance(&expected));
    assert_eq!(
        laravel::db::table(jwallet::persistence::physical(
            &jwallet::persistence::wallet_table()
        ))
        .count()
        .await
        .unwrap(),
        0
    );
}
#[laravel::test(app=crate::support::create_app)]
async fn native_owner_view_retains_actual_owner_live_morph_key_and_wallet_capability(
    _app: laravel::Application,
) {
    use jwallet::models::{HolderRef, ModelOwner};
    struct Host {
        record: std::sync::RwLock<crate::support::buyers::BuyerRecord>,
        holder: HolderRef,
        morph: std::sync::RwLock<String>,
    }
    impl ModelOwner for Host {
        fn holder_ref(&self) -> &HolderRef {
            &self.holder
        }
        fn model_key(&self) -> Option<WalletKey> {
            Some(WalletKey::Integer(
                i64::try_from(self.record.read().unwrap().id).unwrap(),
            ))
        }
        fn model_object(&self) -> Option<&jwallet::cast::ModelObject> {
            Some(self)
        }
    }
    fn morph(host: &Host) -> Result<String, Error> {
        Ok(host.morph.read().unwrap().clone())
    }
    let buyer = BuyerFactory::create().await.unwrap();
    let id = buyer.record.id;
    let native = crate::support::buyers::BuyerRecord::find(id)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(native.name, buyer.record.name);
    let host = Arc::new(Host {
        record: std::sync::RwLock::new(native),
        holder: HolderRef::new(
            "native_alias",
            WalletKey::Integer(i64::try_from(id).unwrap()),
        ),
        morph: std::sync::RwLock::new("native_alias".into()),
    });
    let view = ModelView::owned_model_with_morph(host.clone(), morph);
    assert!(std::ptr::eq(
        view.owner_any().downcast_ref::<Host>().unwrap(),
        host.as_ref()
    ));
    assert_eq!(
        view.key().unwrap(),
        Some(WalletKey::Integer(i64::try_from(id).unwrap()))
    );
    assert_eq!(view.morph_kind().unwrap(), "native_alias");
    let wallet = view.wallet().await.unwrap();
    assert_eq!(wallet.holder_key(), view.key().unwrap());
    assert!(!wallet.exists());
    host.record.write().unwrap().id = id + 17;
    *host.morph.write().unwrap() = "changed_native_alias".into();
    assert_eq!(
        view.key().unwrap(),
        Some(WalletKey::Integer(i64::try_from(id + 17).unwrap()))
    );
    assert_eq!(view.morph_kind().unwrap(), "changed_native_alias");
    // In-memory model mutation does not claim a database key UPDATE.
    assert!(
        crate::support::buyers::BuyerRecord::find(id)
            .await
            .unwrap()
            .is_some()
    );
}

// Native Wallet record identity is independent of holder kind and table text.
struct AliasedWalletRecord {
    state: Arc<jwallet::records::WalletRecordState>,
}
impl jwallet::records::WalletRecord for AliasedWalletRecord {
    fn state(&self) -> &Arc<jwallet::records::WalletRecordState> {
        &self.state
    }
    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
}
struct AliasedWalletFactory;
impl jwallet::records::WalletRecordFactory for AliasedWalletFactory {
    fn route(&self) -> jwallet::records::RecordRoute {
        jwallet::records::RecordRoute::default().with_model_identity(
            jwallet::records::ModelIdentity::of::<AliasedWalletRecord>()
                .with_morph_alias("configured-wallet-alias"),
        )
    }
    fn make(
        &self,
        state: Arc<jwallet::records::WalletRecordState>,
    ) -> Result<Arc<dyn jwallet::records::WalletRecord>, Error> {
        Ok(Arc::new(AliasedWalletRecord { state }))
    }
}
#[test]
fn actual_wallet_record_descriptor_uses_concrete_self_type() {
    use jwallet::records::WalletRecord;
    let record = Arc::new(AliasedWalletRecord {
        state: Arc::new(Default::default()),
    });
    let descriptor = record.model_identity();
    assert_eq!(
        descriptor.type_id(),
        std::any::TypeId::of::<AliasedWalletRecord>()
    );
    assert_eq!(
        descriptor.rust_name(),
        std::any::type_name::<AliasedWalletRecord>()
    );
    let wallet = Wallet::from_record(record);
    assert_eq!(wallet.model_identity().type_id(), descriptor.type_id());
    assert_eq!(
        wallet.model_identity().morph_name(),
        descriptor.morph_name()
    );
    let cast = CastService;
    let view = cast.get_model(ModelInput::wallet(&wallet)).unwrap();
    assert_eq!(view.morph_kind().unwrap(), descriptor.morph_name());
}
#[laravel::test(app=crate::support::create_app)]
async fn configured_wallet_model_alias_survives_sql_hydration_shared_handle_and_relations(
    _app: laravel::Application,
) {
    laravel::resolve::<jwallet::records::ConfiguredRecordFactories>()
        .await
        .unwrap()
        .set_wallet_factory(Arc::new(AliasedWalletFactory));
    let buyer = BuyerFactory::create().await.unwrap();
    let wallet = buyer.wallet().await.unwrap();
    assert!(wallet.record::<AliasedWalletRecord>().is_some());
    wallet.save_or_fail().await.unwrap();
    assert_eq!(
        laravel::db::table(jwallet::persistence::physical(&wallet.get_table()))
            .count()
            .await
            .unwrap(),
        1
    );
    assert_eq!(
        wallet.model_identity().morph_name(),
        "configured-wallet-alias",
        "factory alias belongs to the actual facade instance"
    );
    let cast = CastService;
    let borrowed = cast.get_model(ModelInput::wallet(&wallet)).unwrap();
    assert_eq!(borrowed.morph_kind().unwrap(), "configured-wallet-alias");
    let owned = ModelView::owned_wallet(wallet.clone());
    assert_eq!(owned.morph_kind().unwrap(), "configured-wallet-alias");

    assert_eq!(
        wallet.model_identity().type_id(),
        std::any::TypeId::of::<AliasedWalletRecord>()
    );
    let shared = CastService
        .get_wallet(WalletTarget::Wallet(&wallet), false)
        .await
        .unwrap();
    assert!(std::ptr::eq(
        shared.model_identity(),
        wallet.model_identity()
    ));
    let loaded = jwallet::persistence::find_wallet_by_id(wallet.key().as_ref())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        loaded.model_identity().morph_name(),
        "configured-wallet-alias"
    );
    assert!(loaded.record::<AliasedWalletRecord>().is_some());
    buyer.deposit(10).await.unwrap();
    let recipient = BuyerFactory::create().await.unwrap();
    let transfer = buyer.transfer(&recipient, 2).await.unwrap();
    for related in [
        transfer.from_wallet().await.unwrap().unwrap(),
        transfer.to_wallet().await.unwrap().unwrap(),
    ] {
        assert_eq!(
            related.model_identity().morph_name(),
            "configured-wallet-alias"
        );
    }
}

// Public operations consume the configured model cast; default properties remain lazy.
struct UserCast {
    replacement: Mutex<Option<(u64, Arc<Wallet>)>>,
    original_calls: AtomicUsize,
}
#[async_trait::async_trait]
impl WalletCast for UserCast {
    fn get_model<'a>(&'a self, input: ModelInput<'a>) -> Result<ModelView<'a>, Error> {
        if let Some(buyer) = input.owner_any().downcast_ref::<Buyer>()
            && let Some((source, wallet)) = self.replacement.lock().unwrap().as_ref()
            && buyer.record.id == *source
        {
            self.original_calls.fetch_add(1, Ordering::SeqCst);
            return Ok(ModelView::owned_wallet(wallet.clone()));
        }
        input.into_model()
    }
}
fn user_cast_app() -> laravel::Application {
    crate::support::app_builder()
        .with_services(|services| {
            services.singleton(async |_| {
                Ok(UserCast {
                    replacement: Mutex::new(None),
                    original_calls: AtomicUsize::new(0),
                })
            });
            services.singleton_as(async |app| {
                Ok(app.resolve::<UserCast>().await? as Arc<dyn WalletCast>)
            });
        })
        .create()
}
#[laravel::test(app=user_cast_app)]
async fn public_holder_balance_uses_configured_model_while_default_wallet_property_stays_original(
    _app: laravel::Application,
) {
    let original = BuyerFactory::create().await.unwrap();
    let target = BuyerFactory::create().await.unwrap();
    original.deposit(20).await.unwrap();
    target.deposit(70).await.unwrap();
    let property = original.wallet().await.unwrap();
    let replacement = target.wallet().await.unwrap();
    assert_ne!(property.key(), replacement.key());
    *laravel::resolve::<UserCast>()
        .await
        .unwrap()
        .replacement
        .lock()
        .unwrap() = Some((original.record.id, replacement.clone()));
    let service = laravel::resolve::<jwallet::wallet::WalletService>()
        .await
        .unwrap();
    assert_eq!(
        service.balance(&original).await.unwrap(),
        "70",
        "public operation resolves selected get_wallet for the original User"
    );
    assert_eq!(service.balance_int(&original).await.unwrap(), 70);
    assert_eq!(service.balance_float(&original).await.unwrap(), "0.70");
    assert_eq!(service.balance_float_num(&original).await.unwrap(), 0.7);
    assert_eq!(original.wallet().await.unwrap().key(), property.key());
    assert_eq!(property.balance().await.unwrap(), "20");
    assert!(
        laravel::resolve::<UserCast>()
            .await
            .unwrap()
            .original_calls
            .load(Ordering::SeqCst)
            >= 4
    );
}
#[laravel::test(app=user_cast_app)]
async fn public_holder_money_operations_write_only_selected_wallet_and_payable(
    _app: laravel::Application,
) {
    let original = BuyerFactory::create().await.unwrap();
    let target = BuyerFactory::create().await.unwrap();
    original.deposit(20).await.unwrap();
    let service = laravel::resolve::<jwallet::wallet::WalletService>()
        .await
        .unwrap();
    let intervening = service
        .create_wallet(
            &original,
            vec![(
                "name".into(),
                jwallet::records::AttributeValue::Text("intervening-native-wallet".into()),
            )],
        )
        .await
        .unwrap();
    target.deposit(70).await.unwrap();
    let property = original.wallet().await.unwrap();
    let replacement = target.wallet().await.unwrap();
    assert_ne!(
        replacement.key(),
        Some(WalletKey::Integer(i64::try_from(target.record.id).unwrap())),
        "distinct actual wallet and holder keys prevent accidental equality"
    );
    assert_ne!(intervening.key(), replacement.key());
    assert!(
        replacement
            .record::<crate::support::models::TestWallet>()
            .is_some()
    );
    let expected_morph =
        jwallet::records::ModelIdentity::of::<crate::support::models::TestWallet>()
            .morph_name()
            .to_owned();
    *laravel::resolve::<UserCast>()
        .await
        .unwrap()
        .replacement
        .lock()
        .unwrap() = Some((original.record.id, replacement.clone()));
    let service = laravel::resolve::<jwallet::wallet::WalletService>()
        .await
        .unwrap();
    let deposit = service.deposit(&original, 5, None, true).await.unwrap();
    assert_eq!(
        deposit.wallet_key(),
        replacement.key(),
        "public deposit honors selected original-user cast, not direct property wallet"
    );
    assert_eq!(
        deposit.payable_key(),
        replacement.key(),
        "getHolder still receives the original User and its selected replacement is the Wallet model"
    );
    #[derive(laravel::db::FromRow)]
    struct Actor {
        wallet_id: i64,
        payable_id: i64,
        payable_type: String,
    }
    let actor_table = jwallet::persistence::physical(&jwallet::persistence::transaction_table());
    let actor = laravel::db::table(actor_table.as_str())
        .filter(laravel::db::col("id").eq(public_wallet_key(deposit.key())))
        .first::<Actor>()
        .await
        .unwrap()
        .unwrap();
    assert_eq!(actor.wallet_id, public_wallet_key(replacement.key()));
    assert_eq!(actor.payable_id, public_wallet_key(replacement.key()));
    assert_eq!(actor.payable_type, expected_morph);
    let withdraw = service.withdraw(&original, 2, None, true).await.unwrap();
    assert_eq!(withdraw.wallet_key(), replacement.key());
    let fractional_deposit = service
        .deposit_float(&original, "0.25", None, true)
        .await
        .unwrap();
    assert_eq!(fractional_deposit.wallet_key(), replacement.key());
    assert_eq!(fractional_deposit.amount(), "25");
    let fractional_withdraw = service
        .withdraw_float(&original, "0.03", None, true)
        .await
        .unwrap();
    assert_eq!(fractional_withdraw.wallet_key(), replacement.key());
    assert_eq!(fractional_withdraw.amount(), "-3");
    for transaction in [
        &deposit,
        &withdraw,
        &fractional_deposit,
        &fractional_withdraw,
    ] {
        assert_eq!(transaction.payable_key(), replacement.key());
        let actor = laravel::db::table(actor_table.as_str())
            .filter(laravel::db::col("id").eq(public_wallet_key(transaction.key())))
            .first::<Actor>()
            .await
            .unwrap()
            .unwrap();
        assert_eq!(actor.wallet_id, public_wallet_key(replacement.key()));
        assert_eq!(actor.payable_id, public_wallet_key(replacement.key()));
        assert_eq!(actor.payable_type, expected_morph);
    }
    assert_eq!(property.balance().await.unwrap(), "20");
    assert_eq!(replacement.balance().await.unwrap(), "95");
    let table = jwallet::persistence::physical(&jwallet::persistence::transaction_table());
    assert_eq!(
        laravel::db::table(table.as_str())
            .filter(laravel::db::col("wallet_id").eq(public_wallet_key(property.key())))
            .count()
            .await
            .unwrap(),
        1
    );
    assert_eq!(
        laravel::db::table(table.as_str())
            .filter(laravel::db::col("wallet_id").eq(public_wallet_key(replacement.key())))
            .count()
            .await
            .unwrap(),
        5
    );
}

fn public_wallet_key(key: Option<WalletKey>) -> i64 {
    match key {
        Some(WalletKey::Integer(id)) => id,
        _ => panic!("actual SQL wallet integer key"),
    }
}

// Source-only proposed control for SA-owned payable identity consumer.
struct PayableCast {
    selected: Mutex<Option<(u64, Arc<Buyer>)>>,
}
fn returned_payable_alias(_actual: &Buyer) -> Result<String, Error> {
    Ok("selected-native-payable".into())
}
#[async_trait::async_trait]
impl WalletCast for PayableCast {
    fn get_model<'a>(&'a self, input: ModelInput<'a>) -> Result<ModelView<'a>, Error> {
        if let Some(actual) = input.owner_any().downcast_ref::<Buyer>()
            && let Some((original, replacement)) = self.selected.lock().unwrap().as_ref()
            && actual.record.id == *original
        {
            return Ok(ModelView::owned_model_with_morph(
                replacement.clone(),
                returned_payable_alias,
            ));
        }
        input.into_model()
    }
}
fn payable_cast_app() -> laravel::Application {
    crate::support::app_builder()
        .with_services(|services| {
            services.singleton(async |_| {
                Ok(PayableCast {
                    selected: Mutex::new(None),
                })
            });
            services.singleton_as(async |app| {
                Ok(app.resolve::<PayableCast>().await? as Arc<dyn WalletCast>)
            });
        })
        .create()
}
#[laravel::test(app=payable_cast_app)]
async fn explicit_wallet_deposit_uses_selected_actual_holder_key_and_morph_without_rerouting_wallet(
    _app: laravel::Application,
) {
    let original = BuyerFactory::create().await.unwrap();
    let other = Arc::new(BuyerFactory::create().await.unwrap());
    original.deposit(20).await.unwrap();
    other.deposit(70).await.unwrap();
    let wallet = original.wallet().await.unwrap();
    let other_wallet = other.wallet().await.unwrap();
    assert_ne!(wallet.key(), other_wallet.key());
    *laravel::resolve::<PayableCast>()
        .await
        .unwrap()
        .selected
        .lock()
        .unwrap() = Some((original.record.id, other.clone()));
    // Operational readiness: the selected getHolder has the actual other SQL owner.
    let cast = laravel::resolve::<dyn WalletCast>().await.unwrap();
    let view = cast.get_holder(ModelInput::wallet(&wallet)).await.unwrap();
    assert!(std::ptr::eq(
        view.owner_any().downcast_ref::<Buyer>().unwrap(),
        other.as_ref()
    ));
    assert_eq!(
        view.key().unwrap(),
        Some(WalletKey::Integer(i64::try_from(other.record.id).unwrap()))
    );
    assert_eq!(view.morph_kind().unwrap(), "selected-native-payable");
    drop(view);
    let transaction = wallet.deposit(7, None, true).await.unwrap();
    assert_eq!(
        transaction.wallet_key(),
        wallet.key(),
        "explicit original wallet remains the money destination"
    );
    #[derive(laravel::db::FromRow)]
    struct Stored {
        wallet_id: i64,
        payable_id: i64,
        payable_type: String,
        amount: String,
    }
    let table = jwallet::persistence::physical(&jwallet::persistence::transaction_table());
    let row = laravel::db::table(table.as_str())
        .filter(laravel::db::col("id").eq(payable_cast_key(transaction.key())))
        .first::<Stored>()
        .await
        .unwrap()
        .unwrap();
    assert_eq!(row.wallet_id, payable_cast_key(wallet.key()));
    assert_eq!(
        row.payable_id,
        i64::try_from(other.record.id).unwrap(),
        "actual selected holder key, never original wallet-holder key"
    );
    assert_eq!(row.payable_type, "selected-native-payable");
    assert_eq!(row.amount, "7");
    assert_eq!(wallet.balance().await.unwrap(), "27");
    assert_eq!(other_wallet.balance().await.unwrap(), "70");
}
fn payable_cast_key(key: Option<WalletKey>) -> i64 {
    match key {
        Some(WalletKey::Integer(id)) => id,
        _ => panic!("actual native SQL integer key"),
    }
}
