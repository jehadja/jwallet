// UNREGISTERED / UNCOMPILED source proposal. Local feasibility prototype B only.
// Future installation as one php_parity auxiliary module requires Root activation.
// No Cart/getWallet business implementation and no PHP invalid-object mapping here.
use crate::support::items::{Item, ItemFactory, ItemMeta, ItemMetaFactory, ItemMetaRecord};
use jwallet::{Error, ErrorKind, ErrorOrigin, product::Product};
use std::{
    any::{Any, TypeId},
    collections::HashMap,
    marker::PhantomData,
    sync::{
        Arc, RwLock,
        atomic::{AtomicUsize, Ordering},
    },
};

type DynOwner = dyn Any + Send + Sync;
#[derive(Clone, Debug, PartialEq, Eq)]
enum SourceKey {
    Null,
    Integer(i64),
    Bytes(Vec<u8>),
}
#[derive(Debug)]
enum BoundaryFailure {
    Source(Error),
    NonModelMappingPending, // NOT ModelNotFound / assertion / PHP TypeError mapping.
    NativeUnsignedOutsidePhpInt(u64),
    ProjectionOwnerMismatch,
}
fn unsigned_key(value: u64) -> Result<SourceKey, BoundaryFailure> {
    i64::try_from(value)
        .map(SourceKey::Integer)
        .map_err(|_| BoundaryFailure::NativeUnsignedOutsidePhpInt(value))
}
// Finite concatenation domain; does not implement arbitrary PHP scalar coercion.
fn concat_bytes(key: &SourceKey) -> Vec<u8> {
    match key {
        SourceKey::Null => vec![],
        SourceKey::Integer(n) => n.to_string().into_bytes(),
        SourceKey::Bytes(bytes) => bytes.clone(),
    }
}
#[derive(Clone, Copy)]
struct ModelInput<'a> {
    owner: &'a DynOwner,
}
impl<'a> ModelInput<'a> {
    fn new<T: Any + Send + Sync>(owner: &'a T) -> Self {
        Self { owner }
    }
    fn from_product(product: &'a dyn Product) -> Self {
        Self { owner: product }
    }
    fn source_type(&self) -> TypeId {
        self.owner.type_id()
    }
}
enum Owner<'a> {
    Borrowed(&'a DynOwner),
    Owned(Arc<DynOwner>),
}
trait KeyRead: Send + Sync {
    fn read(&self, owner: &DynOwner) -> Result<SourceKey, BoundaryFailure>;
}
struct TypedRead<T> {
    read: fn(&T) -> Result<SourceKey, BoundaryFailure>,
    marker: PhantomData<fn() -> T>,
}
impl<T: Any + Send + Sync> KeyRead for TypedRead<T> {
    fn read(&self, owner: &DynOwner) -> Result<SourceKey, BoundaryFailure> {
        (self.read)(
            owner
                .downcast_ref::<T>()
                .ok_or(BoundaryFailure::ProjectionOwnerMismatch)?,
        )
    }
}
struct ModelView<'a> {
    owner: Owner<'a>,
    key: Arc<dyn KeyRead>,
}
impl<'a> ModelView<'a> {
    fn borrowed<T: Any + Send + Sync>(
        owner: &'a T,
        read: fn(&T) -> Result<SourceKey, BoundaryFailure>,
    ) -> Self {
        Self {
            owner: Owner::Borrowed(owner),
            key: Arc::new(TypedRead {
                read,
                marker: PhantomData,
            }),
        }
    }
    fn owned<T: Any + Send + Sync>(
        owner: Arc<T>,
        read: fn(&T) -> Result<SourceKey, BoundaryFailure>,
    ) -> Self {
        Self {
            owner: Owner::Owned(owner),
            key: Arc::new(TypedRead {
                read,
                marker: PhantomData,
            }),
        }
    }
    fn owner_any(&self) -> &DynOwner {
        match &self.owner {
            Owner::Borrowed(owner) => *owner,
            Owner::Owned(owner) => owner.as_ref(),
        }
    }
    fn key(&self) -> Result<SourceKey, BoundaryFailure> {
        self.key.read(self.owner_any())
    }
}
trait ModelBinding: Send + Sync {
    fn bind<'a>(&self, owner: &'a DynOwner) -> Result<ModelView<'a>, BoundaryFailure>;
}
struct TypedBinding<T> {
    read: fn(&T) -> Result<SourceKey, BoundaryFailure>,
}
impl<T: Any + Send + Sync> ModelBinding for TypedBinding<T> {
    fn bind<'a>(&self, owner: &'a DynOwner) -> Result<ModelView<'a>, BoundaryFailure> {
        let actual = owner
            .downcast_ref::<T>()
            .ok_or(BoundaryFailure::ProjectionOwnerMismatch)?;
        Ok(ModelView::borrowed(actual, self.read))
    }
}
trait ModelCast: Send + Sync {
    fn get_model<'a>(&'a self, input: ModelInput<'a>) -> Result<ModelView<'a>, BoundaryFailure>;
}
#[derive(Default)]
struct DefaultCast {
    bindings: HashMap<TypeId, Arc<dyn ModelBinding>>,
}
impl DefaultCast {
    fn register<T: Any + Send + Sync>(
        &mut self,
        read: fn(&T) -> Result<SourceKey, BoundaryFailure>,
    ) {
        // Prototype setup assertion only; duplicate registration policy is not adopted.
        assert!(
            self.bindings
                .insert(TypeId::of::<T>(), Arc::new(TypedBinding::<T> { read }))
                .is_none()
        );
    }
}
impl ModelCast for DefaultCast {
    fn get_model<'a>(&'a self, input: ModelInput<'a>) -> Result<ModelView<'a>, BoundaryFailure> {
        self.bindings
            .get(&input.source_type())
            .ok_or(BoundaryFailure::NonModelMappingPending)?
            .bind(input.owner)
    }
}
fn meta_key(owner: &ItemMeta) -> Result<SourceKey, BoundaryFailure> {
    use laravel::model::Model;
    // Exact public doc-hidden SDK member; no dyn Model / getKey invention.
    unsigned_key(*ItemMetaRecord::META.key.get(&owner.record))
}
fn pending_item_key(owner: &Item) -> Result<SourceKey, BoundaryFailure> {
    use laravel::model::Model;
    match &owner.record {
        None => Ok(SourceKey::Null),
        Some(record) => unsigned_key(*crate::support::items::ItemRecord::META.key.get(record)),
    }
}

#[laravel::test(app = crate::support::create_app)]
async fn real_sql_owner_is_actual_item_meta_and_live_key_is_not_holder_snapshot(
    _app: laravel::Application,
) {
    use jwallet::models::WalletOwner;
    let mut item = ItemMetaFactory::create("boundary-native-meta", 82, 9)
        .await
        .unwrap();
    let first = item.record.id;
    let stored = ItemMetaRecord::find(first).await.unwrap().unwrap();
    assert_eq!(stored.name, item.record.name); // Real native SQL roundtrip, no mock row.
    let mut cast = DefaultCast::default();
    cast.register::<ItemMeta>(meta_key);
    {
        let product: &dyn Product = &item;
        let input = ModelInput::from_product(product);
        assert_eq!(input.source_type(), TypeId::of::<ItemMeta>());
        let view = (&cast as &dyn ModelCast).get_model(input).unwrap();
        let actual_owner = view.owner_any().downcast_ref::<ItemMeta>().unwrap();
        assert!(std::ptr::eq(actual_owner, &item));
        assert!(view.owner_any().downcast_ref::<ItemMetaRecord>().is_none());
        assert_eq!(view.key().unwrap(), unsigned_key(first).unwrap());
    } // Drop all owner borrows before a legal native field mutation.
    item.record.id = first.checked_add(17).unwrap();
    {
        let view = cast.get_model(ModelInput::new(&item)).unwrap();
        assert_eq!(view.key().unwrap(), unsigned_key(first + 17).unwrap());
        assert!(
            matches!(item.holder_ref().key, Some(jwallet::state::WalletKey::Integer(n)) if n == i64::try_from(first).unwrap())
        );
    }
    // In-memory mutation is not an SQL UPDATE; do not claim persistent key change.
    assert_eq!(
        ItemMetaRecord::find(first).await.unwrap().unwrap().id,
        first
    );
}

#[laravel::test(app = crate::support::create_app)]
async fn real_pending_item_null_then_actual_native_record_after_legal_mutation(
    _app: laravel::Application,
) {
    let mut pending = Item::new();
    let mut cast = DefaultCast::default();
    cast.register::<Item>(pending_item_key);
    {
        let view = cast.get_model(ModelInput::new(&pending)).unwrap();
        assert!(std::ptr::eq(
            view.owner_any().downcast_ref::<Item>().unwrap(),
            &pending
        ));
        assert_eq!(view.key().unwrap(), SourceKey::Null);
    }
    let mut persisted = ItemFactory::create("boundary-pending", 37, 4)
        .await
        .unwrap();
    let record = persisted.record.take().unwrap();
    let id = record.id;
    pending.record = Some(record);
    let view = cast.get_model(ModelInput::new(&pending)).unwrap();
    assert_eq!(view.key().unwrap(), unsigned_key(id).unwrap());
}

struct PlainModel {
    key: RwLock<SourceKey>,
    reads: AtomicUsize,
    failure: RwLock<Option<Error>>,
}
impl PlainModel {
    fn new(key: SourceKey) -> Self {
        Self {
            key: RwLock::new(key),
            reads: AtomicUsize::new(0),
            failure: RwLock::new(None),
        }
    }
}
fn plain_key(owner: &PlainModel) -> Result<SourceKey, BoundaryFailure> {
    owner.reads.fetch_add(1, Ordering::SeqCst);
    if let Some(error) = owner.failure.read().unwrap().as_ref() {
        return Err(BoundaryFailure::Source(error.clone()));
    }
    Ok(owner.key.read().unwrap().clone())
}
#[test]
fn no_eager_key_custom_accessor_bytes_and_retained_error_identity() {
    let owner = PlainModel::new(SourceKey::Bytes(b"old:\0\xff".to_vec()));
    let mut cast = DefaultCast::default();
    cast.register::<PlainModel>(plain_key);
    let view = (&cast as &dyn ModelCast)
        .get_model(ModelInput::new(&owner))
        .unwrap();
    assert!(std::ptr::eq(
        view.owner_any().downcast_ref::<PlainModel>().unwrap(),
        &owner
    ));
    assert_eq!(owner.reads.load(Ordering::SeqCst), 0);
    assert_eq!(
        view.key().unwrap(),
        SourceKey::Bytes(b"old:\0\xff".to_vec())
    );
    *owner.key.write().unwrap() = SourceKey::Bytes(b"new:\0\xff".to_vec());
    assert_eq!(
        view.key().unwrap(),
        SourceKey::Bytes(b"new:\0\xff".to_vec())
    );
    let previous = Error::from_parts(
        ErrorKind::Runtime,
        "controlled previous",
        "7",
        ErrorOrigin::External,
        None,
    );
    let thrown = Error::from_parts(
        ErrorKind::Runtime,
        "controlled accessor",
        "19",
        ErrorOrigin::External,
        Some(previous.clone()),
    );
    *owner.failure.write().unwrap() = Some(thrown.clone());
    let caught = match view.key() {
        Err(BoundaryFailure::Source(error)) => error,
        _ => panic!("actual accessor error required"),
    };
    assert!(caught.same_instance(&thrown));
    assert!(caught.previous().unwrap().same_instance(&previous));
    assert_eq!(owner.reads.load(Ordering::SeqCst), 3);
}
struct BorrowDifferent {
    returned: PlainModel,
    calls: AtomicUsize,
}
impl ModelCast for BorrowDifferent {
    fn get_model<'a>(&'a self, _input: ModelInput<'a>) -> Result<ModelView<'a>, BoundaryFailure> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        Ok(ModelView::borrowed(&self.returned, plain_key))
    }
}
#[test]
fn custom_borrowed_return_need_not_be_input_or_wallet_and_never_reads_original() {
    let input_owner = PlainModel::new(SourceKey::Integer(7));
    let cast = BorrowDifferent {
        returned: PlainModel::new(SourceKey::Integer(8)),
        calls: AtomicUsize::new(0),
    };
    let view = (&cast as &dyn ModelCast)
        .get_model(ModelInput::new(&input_owner))
        .unwrap();
    assert!(std::ptr::eq(
        view.owner_any().downcast_ref::<PlainModel>().unwrap(),
        &cast.returned
    ));
    assert!(!std::ptr::eq(
        view.owner_any().downcast_ref::<PlainModel>().unwrap(),
        &input_owner
    ));
    assert_eq!(input_owner.reads.load(Ordering::SeqCst), 0);
    assert_eq!(view.key().unwrap(), SourceKey::Integer(8));
    assert_eq!(cast.calls.load(Ordering::SeqCst), 1);
}
struct OwnedDifferent {
    calls: AtomicUsize,
}
impl ModelCast for OwnedDifferent {
    fn get_model<'a>(&'a self, _input: ModelInput<'a>) -> Result<ModelView<'a>, BoundaryFailure> {
        let next = self.calls.fetch_add(1, Ordering::SeqCst);
        Ok(ModelView::owned(
            Arc::new(PlainModel::new(SourceKey::Integer(
                8 + i64::try_from(next).unwrap(),
            ))),
            plain_key,
        ))
    }
}
#[test]
fn custom_owned_returns_retain_actual_owners_and_distinct_instances() {
    let input = PlainModel::new(SourceKey::Integer(1));
    let cast = OwnedDifferent {
        calls: AtomicUsize::new(0),
    };
    let one = cast.get_model(ModelInput::new(&input)).unwrap();
    let two = cast.get_model(ModelInput::new(&input)).unwrap();
    let a = one.owner_any().downcast_ref::<PlainModel>().unwrap();
    let b = two.owner_any().downcast_ref::<PlainModel>().unwrap();
    assert!(!std::ptr::eq(a, b));
    assert!(!std::ptr::eq(a, &input));
    assert_eq!(
        (one.key().unwrap(), two.key().unwrap()),
        (SourceKey::Integer(8), SourceKey::Integer(9))
    );
    assert_eq!(cast.calls.load(Ordering::SeqCst), 2);
    assert_eq!(input.reads.load(Ordering::SeqCst), 0);
}
#[test]
fn owned_model_keeps_exact_referent_alive_without_caller_arc() {
    let owner = Arc::new(PlainModel::new(SourceKey::Integer(8)));
    let weak = Arc::downgrade(&owner);
    let view = ModelView::owned(owner.clone(), plain_key);
    drop(owner);
    assert!(std::ptr::eq(
        view.owner_any().downcast_ref::<PlainModel>().unwrap(),
        weak.upgrade().as_ref().unwrap().as_ref()
    ));
    assert_eq!(view.key().unwrap(), SourceKey::Integer(8));
    drop(view);
    assert!(weak.upgrade().is_none());
}
#[laravel::test(app = crate::support::create_app)]
async fn general_user_cashier_is_not_narrowed_to_wallet_owner(_app: laravel::Application) {
    use crate::support::user_cashier::{UserCashier, UserCashierFactory, UserCashierRecord};
    fn cashier_key(owner: &UserCashier) -> Result<SourceKey, BoundaryFailure> {
        use laravel::model::Model;
        unsigned_key(*UserCashierRecord::META.key.get(&owner.record))
    }
    let cashier = UserCashierFactory::create().await.unwrap();
    let mut cast = DefaultCast::default();
    cast.register::<UserCashier>(cashier_key);
    let view = cast.get_model(ModelInput::new(&cashier)).unwrap();
    assert!(std::ptr::eq(
        view.owner_any().downcast_ref::<UserCashier>().unwrap(),
        &cashier
    ));
    assert_eq!(
        view.key().unwrap(),
        unsigned_key(cashier.record.id).unwrap()
    );
}
#[test]
fn non_model_input_is_representable_and_custom_cast_can_replace_it() {
    struct NonModel;
    let input = NonModel;
    let default = DefaultCast::default();
    assert!(matches!(
        default.get_model(ModelInput::new(&input)),
        Err(BoundaryFailure::NonModelMappingPending)
    ));
    let custom = OwnedDifferent {
        calls: AtomicUsize::new(0),
    };
    let returned = custom.get_model(ModelInput::new(&input)).unwrap();
    assert_eq!(returned.key().unwrap(), SourceKey::Integer(8));
    // This only proves representability, NOT either PHP startup-profile error mapping.
}
#[test]
fn actual_input_type_namespace_and_returned_key_are_separate() {
    struct ProductA;
    struct ProductB;
    let a = ProductA;
    let b = ProductB;
    let cast = OwnedDifferent {
        calls: AtomicUsize::new(0),
    };
    let input_a = ModelInput::new(&a);
    let input_b = ModelInput::new(&b);
    let va = cast.get_model(input_a).unwrap();
    let vb = ModelView::owned(Arc::new(PlainModel::new(SourceKey::Integer(8))), plain_key);
    let ga = (input_a.source_type(), concat_bytes(&va.key().unwrap()));
    let gb = (input_b.source_type(), concat_bytes(&vb.key().unwrap()));
    assert_ne!(ga, gb);
    assert_eq!(ga.1, gb.1); // TypeId is real Any identity, not class text.
    // These are local source-owner stand-ins, not Product implementations or a Cart proof.
}
#[test]
fn typed_key_domain_and_send_sync_control() {
    fn assert_send_sync<T: Send + Sync>() {}
    assert_send_sync::<ModelView<'static>>();
    assert_send_sync::<DefaultCast>();
    assert_eq!(
        unsigned_key(i64::MAX as u64).unwrap(),
        SourceKey::Integer(i64::MAX)
    );
    match unsigned_key(u64::MAX) {
        Err(BoundaryFailure::NativeUnsignedOutsidePhpInt(actual)) => assert_eq!(actual, u64::MAX),
        _ => panic!("checked unsigned range required"),
    }
    assert_eq!(
        concat_bytes(&SourceKey::Bytes(vec![0x78, 0x3a, 0x00, 0xff])),
        vec![0x78, 0x3a, 0x00, 0xff]
    );
    assert_ne!(SourceKey::Null, SourceKey::Bytes(vec![]));
    assert_eq!(
        concat_bytes(&SourceKey::Null),
        concat_bytes(&SourceKey::Bytes(vec![]))
    );
}

#[laravel::test(app = crate::support::create_app)]
async fn real_product_classes_stay_original_when_custom_returned_model_is_plain(
    _app: laravel::Application,
) {
    let item = ItemFactory::create("boundary-class-item", 1, 1)
        .await
        .unwrap();
    let meta = ItemMetaFactory::create("boundary-class-meta", 1, 1)
        .await
        .unwrap();
    let cast = BorrowDifferent {
        returned: PlainModel::new(SourceKey::Integer(8)),
        calls: AtomicUsize::new(0),
    };
    let first = ModelInput::from_product(&item);
    let second = ModelInput::from_product(&meta);
    let returned_a = cast.get_model(first).unwrap();
    let returned_b = cast.get_model(second).unwrap();
    assert_eq!(first.source_type(), TypeId::of::<Item>());
    assert_eq!(second.source_type(), TypeId::of::<ItemMeta>());
    assert_ne!(first.source_type(), second.source_type());
    assert!(std::ptr::eq(
        returned_a.owner_any().downcast_ref::<PlainModel>().unwrap(),
        &cast.returned
    ));
    assert!(std::ptr::eq(
        returned_b.owner_any().downcast_ref::<PlainModel>().unwrap(),
        &cast.returned
    ));
    assert_eq!(returned_a.key().unwrap(), returned_b.key().unwrap());
    // No table, HolderRef.kind, morph string or type_name participates in grouping.
    assert_ne!(
        (
            first.source_type(),
            concat_bytes(&returned_a.key().unwrap())
        ),
        (
            second.source_type(),
            concat_bytes(&returned_b.key().unwrap())
        )
    );
}
struct NonModelProduct {
    holder: jwallet::models::HolderRef,
}
impl jwallet::models::WalletOwner for NonModelProduct {
    fn holder_ref(&self) -> &jwallet::models::HolderRef {
        &self.holder
    }
}
#[async_trait::async_trait]
impl Product for NonModelProduct {
    async fn amount_product(
        &self,
        _customer: &dyn jwallet::product::Customer,
    ) -> Result<jwallet::MinorAmount, Error> {
        panic!("compiler-control product amount must not be invoked")
    }
    fn meta_product(&self) -> Option<jwallet::Metadata> {
        panic!("compiler-control metadata must not be invoked")
    }
}
#[test]
fn non_model_product_erasure_keeps_actual_type_and_custom_cast_runs_before_any_key() {
    let product = NonModelProduct {
        holder: jwallet::models::HolderRef::unsaved("diagnostic-only-unused"),
    };
    let input = ModelInput::from_product(&product);
    assert_eq!(input.source_type(), TypeId::of::<NonModelProduct>());
    assert!(std::ptr::eq(
        input.owner.downcast_ref::<NonModelProduct>().unwrap(),
        &product
    ));
    let default = DefaultCast::default();
    assert!(matches!(
        default.get_model(input),
        Err(BoundaryFailure::NonModelMappingPending)
    ));
    let custom = BorrowDifferent {
        returned: PlainModel::new(SourceKey::Integer(8)),
        calls: AtomicUsize::new(0),
    };
    let returned = (&custom as &dyn ModelCast).get_model(input).unwrap();
    assert_eq!(custom.calls.load(Ordering::SeqCst), 1);
    assert_eq!(returned.key().unwrap(), SourceKey::Integer(8));
}
