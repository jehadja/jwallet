//! Real checkout operations must consume configured policies and live native model facets.
use crate::support::{
    buyers::{Buyer, BuyerFactory},
    items::{Item, ItemFactory},
};
use jwallet::{
    Error, ErrorKind, ErrorOrigin, MinorAmount,
    basket::{
        AvailabilityPolicy, BasketContract, BasketDto, BasketItems, BasketKey, ItemDto,
        ItemDtoContract,
    },
    cart::CartContract,
    cast::{CastService, ModelInput, ModelView, WalletCast},
    eager::{EagerLoader, EagerLoaderService},
    models::{Wallet, WalletOwner, WalletTarget},
    payment::PaymentService,
    product::{Customer, Product},
    repository::{WalletModelRepository, WalletRepository},
    state::WalletKey,
};
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, AtomicUsize, Ordering},
};
#[derive(Default)]
struct State {
    reject: AtomicBool,
    availability_error: Mutex<Option<Error>>,
    forces: Mutex<Vec<bool>>,
    availability_calls: AtomicUsize,
    eager_error: Mutex<Option<Error>>,
    eager_calls: AtomicUsize,
    cast_error: Mutex<Option<Error>>,
    cast_calls: AtomicUsize,
    fail_second: AtomicBool,
    first: Mutex<Option<Arc<Buyer>>>,
    second: Mutex<Option<Arc<Buyer>>>,
    queries: Mutex<Vec<(String, Vec<WalletKey>)>>,
    returned: Mutex<Vec<Arc<Wallet>>>,
}
#[async_trait::async_trait]
impl AvailabilityPolicy for State {
    async fn availability(
        &self,
        _customer: &dyn Customer,
        _basket: &dyn BasketContract,
        force: bool,
    ) -> Result<bool, Error> {
        self.availability_calls.fetch_add(1, Ordering::SeqCst);
        self.forces.lock().unwrap().push(force);
        if let Some(e) = self.availability_error.lock().unwrap().clone() {
            return Err(e);
        }
        Ok(!self.reject.load(Ordering::SeqCst))
    }
}
#[async_trait::async_trait]
impl EagerLoader for State {
    async fn load_wallets(
        &self,
        customer: &dyn Customer,
        basket: &dyn BasketContract,
    ) -> Result<(), Error> {
        self.eager_calls.fetch_add(1, Ordering::SeqCst);
        let error = self.eager_error.lock().unwrap().clone();
        if let Some(e) = error {
            return Err(e);
        }
        laravel::resolve::<EagerLoaderService>()
            .await
            .map_err(Error::from_framework_transport)?
            .load_wallets(customer, basket)
            .await
    }
}
struct SelectedCast(Arc<State>);
#[async_trait::async_trait]
impl WalletCast for SelectedCast {
    fn get_model<'a>(&'a self, input: ModelInput<'a>) -> Result<ModelView<'a>, Error> {
        if !input.owner_any().is::<PriceProduct>() && !input.owner_any().is::<OtherPriceProduct>() {
            return input.into_model();
        }
        let call = self.0.cast_calls.fetch_add(1, Ordering::SeqCst);
        if let Some(e) = self.0.cast_error.lock().unwrap().clone()
            && (!self.0.fail_second.load(Ordering::SeqCst) || call == 1)
        {
            return Err(e);
        }
        let owner = if call > 0 {
            self.0.second.lock().unwrap().clone()
        } else {
            None
        }
        .or_else(|| self.0.first.lock().unwrap().clone());
        match owner {
            Some(actual) => Ok(ModelView::owned_model(actual)),
            None => input.into_model(),
        }
    }
    async fn get_wallet(&self, target: WalletTarget<'_>, save: bool) -> Result<Arc<Wallet>, Error> {
        CastService.get_wallet(target, save).await
    }
}
struct RecordingRepository(Arc<State>);
#[async_trait::async_trait]
impl WalletModelRepository for RecordingRepository {
    async fn find_default_all(
        &self,
        kind: &str,
        keys: &[WalletKey],
    ) -> Result<Vec<Arc<Wallet>>, Error> {
        self.0
            .queries
            .lock()
            .unwrap()
            .push((kind.into(), keys.to_vec()));
        let rows = WalletRepository.find_default_all(kind, keys).await?;
        *self.0.returned.lock().unwrap() = rows.clone();
        Ok(rows)
    }
}
fn app() -> laravel::Application {
    crate::support::app_builder()
        .with_services(|s| {
            s.singleton(async |_| Ok(State::default()));
            s.singleton_as(
                async |s| Ok(s.resolve::<State>().await? as Arc<dyn AvailabilityPolicy>),
            );
            s.singleton_as(async |s| Ok(s.resolve::<State>().await? as Arc<dyn EagerLoader>));
            s.singleton_as(async |s| {
                Ok(Arc::new(SelectedCast(s.resolve::<State>().await?)) as Arc<dyn WalletCast>)
            });
            s.singleton_as(async |s| {
                Ok(Arc::new(RecordingRepository(s.resolve::<State>().await?))
                    as Arc<dyn WalletModelRepository>)
            });
        })
        .create()
}
struct PriceProduct {
    item: Item,
    price: i64,
    prices: Arc<AtomicUsize>,
    meta: Arc<AtomicUsize>,
}
impl WalletOwner for PriceProduct {
    fn model_object(&self) -> Option<&jwallet::cast::ModelObject> {
        Some(self)
    }
    fn holder_ref(&self) -> &jwallet::models::HolderRef {
        self.item.holder_ref()
    }
}
#[async_trait::async_trait]
impl Product for PriceProduct {
    async fn amount_product(&self, _customer: &dyn Customer) -> Result<MinorAmount, Error> {
        self.prices.fetch_add(1, Ordering::SeqCst);
        Ok(self.price.into())
    }
    fn meta_product(&self) -> Option<jwallet::Metadata> {
        self.meta.fetch_add(1, Ordering::SeqCst);
        None
    }
}
async fn product(name: &str, price: i64) -> PriceProduct {
    PriceProduct {
        item: ItemFactory::create(name, price, 100).await.unwrap(),
        price,
        prices: Arc::default(),
        meta: Arc::default(),
    }
}
struct RawCart<'a>(BasketItems<'a>);
impl CartContract for RawCart<'_> {
    fn get_basket(&self) -> Result<Box<dyn BasketContract + '_>, Error> {
        Ok(Box::new(BasketDto::new(
            self.0.clone(),
            serde_json::json!([]),
            None,
        )))
    }
}
fn cart<'a>(products: &[&'a dyn Product]) -> RawCart<'a> {
    RawCart(
        products
            .iter()
            .enumerate()
            .map(|(i, p)| {
                (
                    BasketKey::Integer(i as i64),
                    Arc::new(ItemDto::new(*p, 1, None, None)) as Arc<dyn ItemDtoContract + 'a>,
                )
            })
            .collect(),
    )
}
async fn funded() -> Buyer {
    let b = BuyerFactory::create().await.unwrap();
    b.deposit(100).await.unwrap();
    b
}
fn failure(result: Result<jwallet::payment::PaymentTransfers, Error>) -> Error {
    match result {
        Err(e) => e,
        Ok(_) => panic!("configured checkout rejection was ignored"),
    }
}
fn stock_error() -> Error {
    Error::from_parts(
        ErrorKind::ProductEnded,
        "selected package failure",
        "32",
        ErrorOrigin::Package,
        None,
    )
}
#[laravel::test(app=app)]
async fn forced_checkout_consumes_availability_before_pricing_or_money_writes(
    _app: laravel::Application,
) {
    let b = funded().await;
    let p = product("policy", 10).await;
    let state = laravel::resolve::<State>().await.unwrap();
    state.reject.store(true, Ordering::SeqCst);
    let count = jwallet::models::Transaction::query().count().await.unwrap();
    let e = failure(PaymentService.pay_cart(&b, &cart(&[&p]), true).await);
    assert_eq!(e.kind(), ErrorKind::ProductEnded);
    assert_eq!(*state.forces.lock().unwrap(), vec![true]);
    assert_eq!(p.prices.load(Ordering::SeqCst), 0);
    assert_eq!(
        jwallet::models::Transaction::query().count().await.unwrap(),
        count
    );
}
#[laravel::test(app=app)]
async fn free_checkout_still_consumes_availability_with_false_force(_app: laravel::Application) {
    let b = funded().await;
    let p = product("free", 10).await;
    let state = laravel::resolve::<State>().await.unwrap();
    state.reject.store(true, Ordering::SeqCst);
    let e = failure(PaymentService.pay_free_cart(&b, &cart(&[&p])).await);
    assert_eq!(e.kind(), ErrorKind::ProductEnded);
    assert_eq!(*state.forces.lock().unwrap(), vec![false]);
    assert_eq!(p.prices.load(Ordering::SeqCst), 0);
}
#[laravel::test(app=app)]
async fn safe_cart_absorbs_package_policy_and_atomic_wrapped_runtime_errors(
    _app: laravel::Application,
) {
    let b = funded().await;
    let p = product("safe policy", 10).await;
    let state = laravel::resolve::<State>().await.unwrap();
    *state.availability_error.lock().unwrap() = Some(stock_error());
    assert!(
        PaymentService
            .safe_pay_cart(&b, &cart(&[&p]), false)
            .await
            .unwrap()
            .is_empty()
    );
    let error = Error::runtime("actual nonpackage policy error");
    *state.availability_error.lock().unwrap() = Some(error.clone());
    let actual = failure(PaymentService.pay_cart(&b, &cart(&[&p]), false).await);
    assert_eq!(actual.kind(), ErrorKind::TransactionFailed);
    assert_eq!(actual.code(), "1024");
    assert!(actual.previous().unwrap().same_instance(&error));
    assert!(
        PaymentService
            .safe_pay_cart(&b, &cart(&[&p]), false)
            .await
            .unwrap()
            .is_empty()
    );
    assert_eq!(p.prices.load(Ordering::SeqCst), 0);
}
async fn eager_setup() -> (Buyer, PriceProduct, Arc<Buyer>, Arc<Buyer>, Arc<State>) {
    let b = funded().await;
    let p = product("eager", 10).await;
    let first = Arc::new(BuyerFactory::create().await.unwrap());
    let second = Arc::new(BuyerFactory::create().await.unwrap());
    CastService
        .get_wallet(WalletTarget::Holder(first.as_ref()), true)
        .await
        .unwrap();
    CastService
        .get_wallet(WalletTarget::Holder(second.as_ref()), true)
        .await
        .unwrap();
    first.holder_ref().forget_cached_wallet();
    let state: Arc<State> = laravel::resolve::<State>().await.unwrap().into();
    *state.first.lock().unwrap() = Some(first.clone());
    *state.second.lock().unwrap() = Some(second.clone());
    (b, p, first, second, state)
}
#[laravel::test(app=app)]
async fn eager_groups_selected_live_identity_then_sets_actual_second_cast_relation(
    _app: laravel::Application,
) {
    let (b, p, first, second, state) = eager_setup().await;
    let basket = cart(&[&p]);
    let second_original = second.holder_ref().get_cached_wallet().unwrap();
    laravel::resolve::<EagerLoaderService>()
        .await
        .unwrap()
        .load_wallets(&b, basket.get_basket().unwrap().as_ref())
        .await
        .unwrap();
    assert_eq!(state.cast_calls.load(Ordering::SeqCst), 2);
    assert_eq!(
        *state.queries.lock().unwrap(),
        vec![(
            first.holder_ref().kind.clone(),
            vec![WalletOwner::model_key(first.as_ref()).unwrap()]
        )]
    );
    let actual = second.holder_ref().get_cached_wallet().unwrap();
    assert!(Arc::ptr_eq(&actual, &state.returned.lock().unwrap()[0]));
    assert!(!Arc::ptr_eq(&actual, &second_original));
    assert!(first.holder_ref().get_cached_wallet().is_none());
    assert!(p.holder_ref().get_cached_wallet().is_none());
}
#[laravel::test(app=app)]
async fn eager_loaded_null_skips_lookup_and_does_not_cast_again(_app: laravel::Application) {
    let (b, p, first, _second, state) = eager_setup().await;
    first.holder_ref().set_wallet_relation(None);
    assert!(
        ModelView::owned_model(first)
            .wallet_relation_loaded()
            .unwrap()
    );
    laravel::resolve::<EagerLoaderService>()
        .await
        .unwrap()
        .load_wallets(&b, cart(&[&p]).get_basket().unwrap().as_ref())
        .await
        .unwrap();
    assert_eq!(state.cast_calls.load(Ordering::SeqCst), 1);
    assert!(state.queries.lock().unwrap().is_empty());
}
#[laravel::test(app=app)]
async fn eager_explicit_receiver_skips_cast_and_repository(_app: laravel::Application) {
    let (b, p, _first, _second, state) = eager_setup().await;
    let receiver = CastService
        .get_wallet(b.wallet_target(), false)
        .await
        .unwrap();
    let raw = RawCart(vec![(
        BasketKey::Integer(0),
        Arc::new(ItemDto::new(
            &p,
            1,
            None,
            Some(WalletTarget::Wallet(&receiver)),
        )),
    )]);
    laravel::resolve::<EagerLoaderService>()
        .await
        .unwrap()
        .load_wallets(&b, raw.get_basket().unwrap().as_ref())
        .await
        .unwrap();
    assert_eq!(state.cast_calls.load(Ordering::SeqCst), 0);
    assert!(state.queries.lock().unwrap().is_empty());
}
#[laravel::test(app=app)]
async fn eager_second_cast_failure_is_retained_without_mutating_first_model(
    _app: laravel::Application,
) {
    let (b, p, first, _second, state) = eager_setup().await;
    let error = Error::runtime("second actual cast failed");
    *state.cast_error.lock().unwrap() = Some(error.clone());
    state.fail_second.store(true, Ordering::SeqCst);
    let actual = laravel::resolve::<EagerLoaderService>()
        .await
        .unwrap()
        .load_wallets(&b, cart(&[&p]).get_basket().unwrap().as_ref())
        .await
        .unwrap_err();
    assert!(actual.same_instance(&error));
    assert_eq!(state.cast_calls.load(Ordering::SeqCst), 2);
    assert!(first.holder_ref().get_cached_wallet().is_none());
}
#[laravel::test(app=app)]
async fn refund_consumes_configured_eager_hook_before_selecting_purchases(
    _app: laravel::Application,
) {
    let b = funded().await;
    let p = product("refund hook", 10).await;
    let raw = cart(&[&p]);
    PaymentService.pay_cart(&b, &raw, false).await.unwrap();
    let state = laravel::resolve::<State>().await.unwrap();
    let error = Error::runtime("actual configured refund eager failure");
    *state.eager_error.lock().unwrap() = Some(error.clone());
    let count = jwallet::models::Transaction::query().count().await.unwrap();
    let actual = PaymentService
        .refund_cart(&b, &raw, false, false)
        .await
        .unwrap_err();
    assert_eq!(actual.kind(), ErrorKind::TransactionFailed);
    assert_eq!(actual.code(), "1024");
    assert!(actual.previous().unwrap().same_instance(&error));
    assert_eq!(
        jwallet::models::Transaction::query().count().await.unwrap(),
        count
    );
}
#[laravel::test(app=app)]
async fn pricing_reuses_selected_live_key_for_same_original_product_class(
    _app: laravel::Application,
) {
    let b = funded().await;
    let first = product("price first", 10).await;
    let second = product("price second", 20).await;
    let target = Arc::new(BuyerFactory::create().await.unwrap());
    target.wallet().await.unwrap();
    let state = laravel::resolve::<State>().await.unwrap();
    *state.first.lock().unwrap() = Some(target);
    PaymentService
        .pay_cart(&b, &cart(&[&first, &second]), false)
        .await
        .unwrap();
    assert_eq!(first.prices.load(Ordering::SeqCst), 1);
    assert_eq!(second.prices.load(Ordering::SeqCst), 0);
    assert_eq!(b.balance().await.unwrap(), "80");
}
struct PriceRead<'a> {
    product: &'a dyn Product,
    receiving: WalletTarget<'a>,
    reads: Arc<AtomicUsize>,
}
impl ItemDtoContract for PriceRead<'_> {
    fn get_items(&self) -> Result<Vec<&dyn Product>, Error> {
        Ok(vec![self.product])
    }
    fn count(&self) -> i64 {
        1
    }
    fn product(&self) -> &dyn Product {
        self.product
    }
    fn price_per_item(&self) -> Option<MinorAmount> {
        self.reads.fetch_add(1, Ordering::SeqCst);
        Some(1.into())
    }
    fn receiving(&self) -> Option<&WalletTarget<'_>> {
        Some(&self.receiving)
    }
}
#[laravel::test(app=app)]
async fn explicit_price_still_casts_product_before_reading_price_or_product_metadata(
    _app: laravel::Application,
) {
    let b = funded().await;
    let p = product("explicit", 10).await;
    let receiver = CastService
        .get_wallet(WalletTarget::Holder(&p), true)
        .await
        .unwrap();
    let reads = Arc::new(AtomicUsize::new(0));
    let entry = Arc::new(PriceRead {
        product: &p,
        receiving: WalletTarget::Wallet(&receiver),
        reads: reads.clone(),
    });
    let raw = RawCart(vec![(BasketKey::Integer(0), entry)]);
    let state = laravel::resolve::<State>().await.unwrap();
    let error = Error::runtime("price-key cast failure");
    *state.cast_error.lock().unwrap() = Some(error.clone());
    let actual = failure(PaymentService.pay_cart(&b, &raw, false).await);
    assert_eq!(actual.kind(), ErrorKind::TransactionFailed);
    assert_eq!(actual.code(), "1024");
    assert!(actual.previous().unwrap().same_instance(&error));
    assert_eq!(reads.load(Ordering::SeqCst), 0);
    assert_eq!(p.meta.load(Ordering::SeqCst), 0);
}
#[laravel::test(app=app)]
async fn safe_single_pay_propagates_package_cart_construction_error_identity(
    _app: laravel::Application,
) {
    let b = funded().await;
    let p = product("construct pay", 10).await;
    let state = laravel::resolve::<State>().await.unwrap();
    let error = stock_error();
    *state.cast_error.lock().unwrap() = Some(error.clone());
    let actual = match PaymentService.safe_pay(&b, &p, false).await {
        Err(e) => e,
        Ok(_) => panic!("safe boundary swallowed Cart construction error"),
    };
    assert!(actual.same_instance(&error));
}
#[laravel::test(app=app)]
async fn safe_single_refund_propagates_package_cart_construction_error_identity(
    _app: laravel::Application,
) {
    let b = funded().await;
    let p = product("construct refund", 10).await;
    let state = laravel::resolve::<State>().await.unwrap();
    let error = stock_error();
    *state.cast_error.lock().unwrap() = Some(error.clone());
    let actual = PaymentService
        .safe_refund(&b, &p, false, false)
        .await
        .unwrap_err();
    assert!(actual.same_instance(&error));
}

#[laravel::test(app=app)]
async fn single_cart_runtime_error_stays_outside_atomic_and_keeps_identity(
    _app: laravel::Application,
) {
    let b = funded().await;
    let p = product("construction runtime", 10).await;
    let state = laravel::resolve::<State>().await.unwrap();
    let error = Error::runtime("actual construction failure");
    *state.cast_error.lock().unwrap() = Some(error.clone());
    let actual = match PaymentService.safe_pay(&b, &p, false).await {
        Err(e) => e,
        Ok(_) => panic!("construction failure was ignored"),
    };
    assert!(actual.same_instance(&error));
}
struct OtherPriceProduct(PriceProduct);
impl WalletOwner for OtherPriceProduct {
    fn model_object(&self) -> Option<&jwallet::cast::ModelObject> {
        Some(self)
    }
    fn holder_ref(&self) -> &jwallet::models::HolderRef {
        self.0.holder_ref()
    }
}
#[async_trait::async_trait]
impl Product for OtherPriceProduct {
    async fn amount_product(&self, customer: &dyn Customer) -> Result<MinorAmount, Error> {
        self.0.amount_product(customer).await
    }
    fn meta_product(&self) -> Option<jwallet::Metadata> {
        self.0.meta_product()
    }
}
#[laravel::test(app=app)]
async fn selected_same_key_does_not_merge_distinct_original_product_types(
    _app: laravel::Application,
) {
    let b = funded().await;
    let first = product("first type", 10).await;
    let second = OtherPriceProduct(product("second type", 20).await);
    let target = Arc::new(BuyerFactory::create().await.unwrap());
    target.wallet().await.unwrap();
    let state = laravel::resolve::<State>().await.unwrap();
    *state.first.lock().unwrap() = Some(target);
    PaymentService
        .pay_cart(&b, &cart(&[&first, &second]), false)
        .await
        .unwrap();
    assert_eq!(first.prices.load(Ordering::SeqCst), 1);
    assert_eq!(second.0.prices.load(Ordering::SeqCst), 1);
    assert_eq!(b.balance().await.unwrap(), "70");
}
