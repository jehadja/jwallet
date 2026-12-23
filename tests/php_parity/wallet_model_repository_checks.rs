//! UNREGISTERED / UNEXECUTED real-SQL consumer controls. Root owns implementation.
//! Operational WalletModelRepository defaults must exist before any behavioral red.
//! Default wallet property/MorphOne withTrashed is intentionally NOT redirected.
use crate::support::{
    buyers::BuyerFactory,
    items::{Item, ItemFactory},
    users::UserFactory,
};
use jwallet::{
    Error, ErrorKind, ErrorOrigin,
    models::{Wallet, WalletOwner},
    records::{AttributeValue as A, Attributes},
    repository::{WalletModelRepository, WalletRepository},
    state::WalletKey,
    wallet::WalletService,
};
use std::sync::{Arc, Mutex};
#[derive(Clone, Copy, Debug, PartialEq)]
enum Op {
    Create,
    FindId,
    FindUuid,
    FindSlug,
    GetId,
    GetUuid,
    GetSlug,
    DefaultAll,
}
#[derive(Clone, Debug)]
enum Call {
    Create(Attributes),
    Id(Op, i64),
    Uuid(Op, String),
    Slug(Op, String, Option<WalletKey>, String),
    DefaultAll(String, Vec<WalletKey>),
}
#[derive(Default)]
struct RecordingRepository {
    base: WalletRepository,
    calls: Mutex<Vec<Call>>,
    failure: Mutex<Option<(Op, Error)>>,
    get_override: Mutex<Option<Arc<Wallet>>>,
    eager_returned: Mutex<Vec<Arc<Wallet>>>,
}
impl RecordingRepository {
    fn enter(&self, op: Op, call: Call) -> Result<(), Error> {
        self.calls.lock().unwrap().push(call);
        if let Some((selected, error)) = self.failure.lock().unwrap().clone()
            && op == selected
        {
            return Err(error);
        }
        Ok(())
    }
    fn clear(&self) {
        self.calls.lock().unwrap().clear();
        self.eager_returned.lock().unwrap().clear();
    }
}
#[async_trait::async_trait]
impl WalletModelRepository for RecordingRepository {
    async fn create(&self, mut attributes: Attributes) -> Result<Arc<Wallet>, Error> {
        self.enter(Op::Create, Call::Create(attributes.clone()))?;
        attributes.retain(|(name, _)| name != "description");
        attributes.push((
            "description".into(),
            A::Text("created by configured repository".into()),
        ));
        self.base.create(attributes).await
    }
    async fn find_by_id(&self, id: i64) -> Result<Option<Arc<Wallet>>, Error> {
        self.enter(Op::FindId, Call::Id(Op::FindId, id))?;
        self.base.find_by_id(id).await
    }
    async fn find_by_uuid(&self, uuid: &str) -> Result<Option<Arc<Wallet>>, Error> {
        self.enter(Op::FindUuid, Call::Uuid(Op::FindUuid, uuid.into()))?;
        self.base.find_by_uuid(uuid).await
    }
    async fn find_by_slug(
        &self,
        kind: &str,
        id: Option<&WalletKey>,
        slug: &str,
    ) -> Result<Option<Arc<Wallet>>, Error> {
        self.enter(
            Op::FindSlug,
            Call::Slug(Op::FindSlug, kind.into(), id.cloned(), slug.into()),
        )?;
        self.base.find_by_slug(kind, id, slug).await
    }
    async fn get_by_id(&self, id: i64) -> Result<Arc<Wallet>, Error> {
        self.enter(Op::GetId, Call::Id(Op::GetId, id))?;
        let replacement = self.get_override.lock().unwrap().clone();
        if let Some(actual) = replacement {
            return Ok(actual);
        }
        self.base.get_by_id(id).await
    }
    async fn get_by_uuid(&self, uuid: &str) -> Result<Arc<Wallet>, Error> {
        self.enter(Op::GetUuid, Call::Uuid(Op::GetUuid, uuid.into()))?;
        let replacement = self.get_override.lock().unwrap().clone();
        if let Some(actual) = replacement {
            return Ok(actual);
        }
        self.base.get_by_uuid(uuid).await
    }
    async fn get_by_slug(
        &self,
        kind: &str,
        id: Option<&WalletKey>,
        slug: &str,
    ) -> Result<Arc<Wallet>, Error> {
        self.enter(
            Op::GetSlug,
            Call::Slug(Op::GetSlug, kind.into(), id.cloned(), slug.into()),
        )?;
        let replacement = self.get_override.lock().unwrap().clone();
        if let Some(actual) = replacement {
            return Ok(actual);
        }
        self.base.get_by_slug(kind, id, slug).await
    }
    async fn find_default_all(
        &self,
        kind: &str,
        ids: &[WalletKey],
    ) -> Result<Vec<Arc<Wallet>>, Error> {
        self.enter(Op::DefaultAll, Call::DefaultAll(kind.into(), ids.to_vec()))?;
        let actual = self.base.find_default_all(kind, ids).await?;
        *self.eager_returned.lock().unwrap() = actual.clone();
        Ok(actual)
    }
}
fn app() -> laravel::Application {
    crate::support::app_builder()
        .with_services(|services| {
            services.singleton(async |_| Ok(RecordingRepository::default()));
            services.singleton_as(async |app| {
                Ok(app.resolve::<RecordingRepository>().await? as Arc<dyn WalletModelRepository>)
            });
        })
        .create()
}
fn key(wallet: &Wallet) -> i64 {
    match wallet.key() {
        Some(WalletKey::Integer(id)) => id,
        _ => panic!("persisted SQL key"),
    }
}
fn value<'a>(attrs: &'a Attributes, name: &str) -> Option<&'a A> {
    attrs.iter().find(|(k, _)| k == name).map(|(_, v)| v)
}
async fn count(table: &str) -> u64 {
    laravel::db::table(jwallet::persistence::physical(table))
        .count()
        .await
        .unwrap()
}
fn failure<T>(result: Result<T, Error>) -> Error {
    match result {
        Err(actual) => actual,
        Ok(_) => panic!("actual unexpected success"),
    }
}

#[laravel::test(app=app)]
async fn explicit_create_consumes_configured_repository_with_merged_real_owner_attributes(
    _app: laravel::Application,
) {
    let user = UserFactory::create().await.unwrap();
    let service = laravel::resolve::<WalletService>().await.unwrap();
    let repo = laravel::resolve::<RecordingRepository>().await.unwrap();
    repo.clear();
    let wallet = service
        .create_wallet(
            &user,
            vec![
                ("name".into(), A::Text("Holiday fund".into())),
                (
                    "meta".into(),
                    A::Json(serde_json::json!({"source":"caller"})),
                ),
                (
                    "holder_type".into(),
                    A::Text("must not override owner".into()),
                ),
                ("holder_id".into(), A::Integer(999)),
            ],
        )
        .await
        .unwrap();
    let calls = repo.calls.lock().unwrap().clone();
    let [Call::Create(attrs)] = calls.as_slice() else {
        panic!("actual calls {calls:?}")
    };
    assert_eq!(
        value(attrs, "holder_type"),
        Some(&A::Text(WalletOwner::holder_ref(&user).kind.clone()))
    );
    assert_eq!(value(attrs, "holder_id"), Some(&A::Integer(user.key())));
    assert_eq!(value(attrs, "uuid"), Some(&A::Text(wallet.uuid())));
    assert_eq!(
        wallet.record_state().unwrap().attribute("description"),
        Some(A::Text("created by configured repository".into()))
    );
    drop(calls);
    #[derive(laravel::db::FromRow)]
    struct Row {
        description: String,
        holder_id: i64,
        slug: String,
    }
    let row = laravel::db::table(jwallet::persistence::physical(&wallet.get_table()))
        .filter(laravel::db::col("id").eq(key(&wallet)))
        .get::<Row>()
        .await
        .unwrap()
        .pop()
        .unwrap();
    assert_eq!(row.description, "created by configured repository");
    assert_eq!(row.holder_id, user.key());
    assert_eq!(row.slug, "holiday-fund");
    assert_eq!(count(&jwallet::persistence::transaction_table()).await, 0);
}
#[laravel::test(app=app)]
async fn explicit_find_methods_consume_configured_read_hooks(_app: laravel::Application) {
    let user = UserFactory::create().await.unwrap();
    let service = laravel::resolve::<WalletService>().await.unwrap();
    let wallet = service
        .create_wallet(&user, vec![("name".into(), A::Text("Savings".into()))])
        .await
        .unwrap();
    let repo = laravel::resolve::<RecordingRepository>().await.unwrap();
    repo.clear();
    assert_eq!(
        service
            .find_by_id(key(&wallet))
            .await
            .unwrap()
            .unwrap()
            .key(),
        wallet.key()
    );
    assert_eq!(
        service
            .find_by_uuid(&wallet.uuid())
            .await
            .unwrap()
            .unwrap()
            .key(),
        wallet.key()
    );
    assert_eq!(
        service
            .find_by_slug(&user, "savings")
            .await
            .unwrap()
            .unwrap()
            .key(),
        wallet.key()
    );
    let calls = repo.calls.lock().unwrap().clone();
    assert!(
        matches!(calls.as_slice(),[Call::Id(Op::FindId,id),Call::Uuid(Op::FindUuid,uuid),Call::Slug(Op::FindSlug,kind,holder,slug)]
        if *id==key(&wallet)&&uuid==&wallet.uuid()&&slug=="savings"
        &&kind==&WalletOwner::holder_ref(&user).kind&&holder==&Some(WalletKey::Integer(user.key())))
    );
}
#[laravel::test(app=app)]
async fn explicit_get_overrides_are_separate_from_find_and_return_actual_selected_model(
    _app: laravel::Application,
) {
    let user = UserFactory::create().await.unwrap();
    let service = laravel::resolve::<WalletService>().await.unwrap();
    let first = service
        .create_wallet(&user, vec![("name".into(), A::Text("First".into()))])
        .await
        .unwrap();
    let selected = service
        .create_wallet(&user, vec![("name".into(), A::Text("Selected".into()))])
        .await
        .unwrap();
    let repo = laravel::resolve::<RecordingRepository>().await.unwrap();
    *repo.get_override.lock().unwrap() = Some(selected.clone());
    repo.clear();
    assert!(Arc::ptr_eq(
        &service.get_by_id(key(&first)).await.unwrap(),
        &selected
    ));
    assert!(Arc::ptr_eq(
        &service.get_by_uuid(&first.uuid()).await.unwrap(),
        &selected
    ));
    assert!(Arc::ptr_eq(
        &service.get_by_slug(&user, "first").await.unwrap(),
        &selected
    ));
    let calls = repo.calls.lock().unwrap().clone();
    assert!(matches!(
        calls.as_slice(),
        [
            Call::Id(Op::GetId, _),
            Call::Uuid(Op::GetUuid, _),
            Call::Slug(Op::GetSlug, _, _, _)
        ]
    ));
    drop(calls);
    assert_eq!(count(&jwallet::persistence::wallet_table()).await, 2);
}
#[laravel::test(app=app)]
async fn repository_create_and_read_errors_retain_identity_without_writes(
    _app: laravel::Application,
) {
    let user = UserFactory::create().await.unwrap();
    let service = laravel::resolve::<WalletService>().await.unwrap();
    let repo = laravel::resolve::<RecordingRepository>().await.unwrap();
    let expected = Error::runtime("actual repository failure");
    *repo.failure.lock().unwrap() = Some((Op::Create, expected.clone()));
    assert!(
        failure(
            service
                .create_wallet(&user, vec![("name".into(), A::Text("Fails".into()))])
                .await
        )
        .same_instance(&expected)
    );
    *repo.failure.lock().unwrap() = Some((Op::FindId, expected.clone()));
    assert!(failure(service.find_by_id(123).await).same_instance(&expected));
    *repo.failure.lock().unwrap() = Some((Op::GetId, expected.clone()));
    assert!(failure(service.get_by_id(123).await).same_instance(&expected));
    assert_eq!(count(&jwallet::persistence::wallet_table()).await, 0);
    assert_eq!(count(&jwallet::persistence::transaction_table()).await, 0);
}
#[laravel::test(app=app)]
async fn basket_eager_lookup_uses_one_default_batch_and_actual_returned_wallets(
    _app: laravel::Application,
) {
    let buyer = BuyerFactory::create().await.unwrap();
    buyer.deposit(100).await.unwrap();
    let first = ItemFactory::create("First", 10, 10).await.unwrap();
    let second = ItemFactory::create("Second", 20, 10).await.unwrap();
    let cast = laravel::resolve::<dyn jwallet::cast::WalletCast>()
        .await
        .unwrap();
    for product in [&first, &second] {
        cast.get_wallet(jwallet::models::WalletTarget::Holder(product), true)
            .await
            .unwrap();
    }
    let ids = [
        i64::try_from(first.record.as_ref().unwrap().id).unwrap(),
        i64::try_from(second.record.as_ref().unwrap().id).unwrap(),
    ];
    let fresh = Item::find_by_keys(&ids).await.unwrap();
    assert_eq!(fresh.len(), 2);
    for product in &fresh {
        assert!(
            WalletOwner::holder_ref(product)
                .get_cached_wallet()
                .is_none()
        );
    }
    let math = laravel::resolve::<dyn jwallet::math::MathOperations>()
        .await
        .unwrap();
    let cart = jwallet::cart::Cart::new(cast.into(), math.into())
        .with_items(vec![&fresh[0], &fresh[1], &fresh[0]])
        .unwrap();
    let repo = laravel::resolve::<RecordingRepository>().await.unwrap();
    repo.clear();
    let transfers = laravel::resolve::<jwallet::payment::PaymentService>()
        .await
        .unwrap()
        .pay_cart(&buyer, &cart, false)
        .await
        .unwrap();
    assert_eq!(transfers.len(), 3);
    let calls = repo.calls.lock().unwrap().clone();
    let actual: Vec<_> = calls
        .iter()
        .filter_map(|call| match call {
            Call::DefaultAll(kind, ids) => Some((kind, ids)),
            _ => None,
        })
        .collect();
    assert_eq!(actual.len(), 1);
    assert_eq!(actual[0].0, &WalletOwner::holder_ref(&fresh[0]).kind);
    assert_eq!(
        actual[0].1,
        &vec![WalletKey::Integer(ids[0]), WalletKey::Integer(ids[1])]
    );
    drop(calls);
    let returned = repo.eager_returned.lock().unwrap().clone();
    assert_eq!(returned.len(), 2);
    for product in &fresh {
        let cached = WalletOwner::holder_ref(product)
            .get_cached_wallet()
            .unwrap();
        let native = returned
            .iter()
            .find(|wallet| wallet.holder_key() == WalletOwner::model_key(product))
            .unwrap();
        assert!(Arc::ptr_eq(&cached, native));
    }
    assert_eq!(count(&jwallet::persistence::transaction_table()).await, 7);
}
#[laravel::test(app=app)]
async fn eager_repository_failure_inside_payment_wraps_actual_cause_before_money_writes(
    _app: laravel::Application,
) {
    let buyer = BuyerFactory::create().await.unwrap();
    buyer.deposit(100).await.unwrap();
    let item = ItemFactory::create("Failed eager", 10, 10).await.unwrap();
    let cast = laravel::resolve::<dyn jwallet::cast::WalletCast>()
        .await
        .unwrap();
    cast.get_wallet(jwallet::models::WalletTarget::Holder(&item), true)
        .await
        .unwrap();
    let fresh = Item::find_by_keys(&[i64::try_from(item.record.as_ref().unwrap().id).unwrap()])
        .await
        .unwrap();
    let math = laravel::resolve::<dyn jwallet::math::MathOperations>()
        .await
        .unwrap();
    let cart = jwallet::cart::Cart::new(cast.into(), math.into())
        .with_item(&fresh[0], 1, None, None)
        .unwrap();
    let repo = laravel::resolve::<RecordingRepository>().await.unwrap();
    let expected = Error::runtime("actual eager repository failure");
    *repo.failure.lock().unwrap() = Some((Op::DefaultAll, expected.clone()));
    repo.clear();
    let actual = failure(
        laravel::resolve::<jwallet::payment::PaymentService>()
            .await
            .unwrap()
            .pay_cart(&buyer, &cart, false)
            .await,
    );
    assert_eq!(
        (actual.kind(), actual.origin(), actual.code()),
        (ErrorKind::TransactionFailed, ErrorOrigin::Package, "1024")
    );
    assert!(actual.previous().unwrap().same_instance(&expected));
    assert_eq!(buyer.balance_int().await.unwrap(), 100);
    assert_eq!(count(&jwallet::persistence::transaction_table()).await, 1);
    assert_eq!(count(&jwallet::persistence::transfer_table()).await, 0);
    assert!(
        WalletOwner::holder_ref(&fresh[0])
            .get_cached_wallet()
            .is_none()
    );
}

#[laravel::test(app=app)]
async fn default_missing_lookup_wraps_actual_typed_native_query_cause(_app: laravel::Application) {
    // Actual empty SQL readiness, not a synthetic Error::from_parts stand-in.
    assert_eq!(count(&jwallet::persistence::wallet_table()).await, 0);
    let factories = laravel::resolve::<jwallet::records::ConfiguredRecordFactories>()
        .await
        .unwrap();
    let identity = factories
        .wallet_factory()
        .route()
        .model_identity
        .expect("configured actual query-model identity");
    let service = laravel::resolve::<WalletService>().await.unwrap();
    let actual = failure(service.get_by_id(123).await);
    assert_eq!(
        (actual.kind(), actual.origin(), actual.code()),
        (ErrorKind::ModelNotFound, ErrorOrigin::Package, "2048")
    );
    let previous = actual
        .previous()
        .expect("actual missing-query cause retained");
    assert_eq!(
        (previous.kind(), previous.origin()),
        (ErrorKind::RecordsNotFound, ErrorOrigin::External)
    );
    let native = previous
        .native_error::<laravel::model::ModelNotFound>()
        .expect("retain concrete SDK ModelNotFound after real query returned None");
    assert_eq!(native.model, identity.rust_name());
    assert_eq!(native.key, None); // first_or_fail query shape, not find_or_fail key shape
    assert_eq!(count(&jwallet::persistence::wallet_table()).await, 0);
    assert_eq!(count(&jwallet::persistence::transaction_table()).await, 0);
}
