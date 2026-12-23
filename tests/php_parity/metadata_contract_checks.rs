//! Pure typed metadata contracts; no wallet behavior, SQL or source parity credit.
use jwallet::{
    Error, ErrorKind,
    cast::{CastService, DefaultWalletMetadata, ModelInput, ModelView},
    models::{HolderRef, ModelOwner, PayableModel, Wallet, WalletOwner},
    state::WalletKey,
};
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicUsize, Ordering},
};

struct Owner {
    holder: HolderRef,
    key: Arc<Mutex<Option<WalletKey>>>,
    slug: Arc<Mutex<Option<String>>>,
    reads: Arc<AtomicUsize>,
}
impl Owner {
    fn pending() -> Self {
        Self {
            holder: HolderRef::unsaved_with_key("metadata-owner", WalletKey::Integer(7)),
            key: Arc::new(Mutex::new(Some(WalletKey::Integer(7)))),
            slug: Arc::new(Mutex::new(Some("first".into()))),
            reads: Arc::new(AtomicUsize::new(0)),
        }
    }
}
impl ModelOwner for Owner {
    fn model_object(&self) -> Option<&jwallet::cast::ModelObject> {
        Some(self)
    }
    fn holder_ref(&self) -> &HolderRef {
        &self.holder
    }
    fn model_key(&self) -> Option<WalletKey> {
        self.reads.fetch_add(1, Ordering::SeqCst);
        self.key.lock().unwrap().clone()
    }
    fn dynamic_default_slug(&self) -> Option<String> {
        self.slug.lock().unwrap().clone()
    }
    fn owned_model(&self) -> Option<Arc<dyn PayableModel>> {
        let holder = match self.key.lock().unwrap().clone() {
            Some(key) => HolderRef::unsaved_with_key(self.holder.kind.clone(), key),
            None => HolderRef::unsaved(self.holder.kind.clone()),
        };
        holder.mark_exists(self.model_exists());
        Some(Arc::new(Self {
            holder,
            key: self.key.clone(),
            slug: self.slug.clone(),
            reads: self.reads.clone(),
        }))
    }
}

#[test]
fn holder_lifecycle_is_explicit_shared_and_independent_of_a_present_key() {
    let saved = HolderRef::new("saved", WalletKey::Integer(7));
    assert!(saved.model_exists());
    assert!(!HolderRef::unsaved("pending").model_exists());
    let pending = HolderRef::unsaved_with_key("pending", WalletKey::Integer(7));
    assert!(pending.key.is_some());
    assert!(!pending.model_exists());
    let retained = pending.clone();
    retained.mark_exists(true);
    assert!(pending.model_exists());
    pending.mark_exists(false);
    assert!(!retained.model_exists());
    assert_eq!(pending.key, Some(WalletKey::Integer(7)));
    pending.set_model_connection(Some("ledger".into()));
    assert_eq!(retained.model_connection().as_deref(), Some("ledger"));
}

#[test]
fn borrowed_general_model_metadata_is_lazy_live_and_keeps_actual_identity() {
    let owner = Owner::pending();
    let view = CastService
        .get_model(ModelInput::model(&owner).unwrap())
        .unwrap();
    assert!(std::ptr::eq(
        view.owner_any().downcast_ref::<Owner>().unwrap(),
        &owner
    ));
    assert_eq!(owner.reads.load(Ordering::SeqCst), 0);
    let metadata = view.default_wallet_metadata().unwrap();
    assert!(!metadata.model_exists().unwrap());
    assert_eq!(metadata.relation_morph().unwrap(), "metadata-owner");
    assert_eq!(
        metadata.dynamic_default_slug().unwrap().as_deref(),
        Some("first")
    );
    assert_eq!(owner.reads.load(Ordering::SeqCst), 0);
    *owner.key.lock().unwrap() = Some(WalletKey::Integer(9));
    *owner.slug.lock().unwrap() = Some("later".into());
    owner.holder.mark_exists(true);
    owner
        .holder
        .set_model_connection(Some("later-connection".into()));
    assert_eq!(
        metadata.relation_key().unwrap(),
        Some(WalletKey::Integer(9))
    );
    assert_eq!(view.key().unwrap(), Some(WalletKey::Integer(9)));
    assert_eq!(
        metadata.dynamic_default_slug().unwrap().as_deref(),
        Some("later")
    );
    assert!(metadata.model_exists().unwrap());
    assert_eq!(
        metadata.model_connection().unwrap().as_deref(),
        Some("later-connection")
    );
    assert_eq!(owner.reads.load(Ordering::SeqCst), 2);
}

#[test]
fn owned_model_metadata_and_roundtrip_retain_actual_owner_state() {
    let owner = Arc::new(Owner::pending());
    let key = owner.key.clone();
    let view = ModelView::owned_model(owner.clone());
    assert!(std::ptr::eq(
        view.owner_any().downcast_ref::<Owner>().unwrap(),
        owner.as_ref()
    ));
    let view = ModelInput::from_view(view).into_model().unwrap();
    drop(owner);
    *key.lock().unwrap() = Some(WalletKey::Integer(11));
    let metadata = view.default_wallet_metadata().unwrap();
    assert_eq!(
        metadata.relation_key().unwrap(),
        Some(WalletKey::Integer(11))
    );
    let retained = metadata.retain_without_relations().unwrap().unwrap();
    let actual = retained.as_any().downcast_ref::<Owner>().unwrap();
    assert!(Arc::ptr_eq(&actual.key, &key));
    assert_eq!(retained.model_key(), Some(WalletKey::Integer(11)));
    assert!(!retained.model_exists());
}

#[test]
fn wallet_metadata_reads_actual_record_lifecycle_and_has_no_invented_payable_projection() {
    let wallet = Arc::new(Wallet::default());
    let view = ModelView::owned_wallet(wallet.clone());
    let metadata = view.default_wallet_metadata().unwrap();
    assert!(!metadata.model_exists().unwrap());
    assert_eq!(metadata.relation_key().unwrap(), None);
    wallet
        .record_state()
        .unwrap()
        .mark_persisted(WalletKey::Integer(23));
    assert!(metadata.model_exists().unwrap());
    assert_eq!(
        metadata.relation_key().unwrap(),
        Some(WalletKey::Integer(23))
    );
    assert_eq!(
        metadata.relation_morph().unwrap(),
        wallet.model_identity().morph_name()
    );
    assert_eq!(metadata.dynamic_default_slug().unwrap(), None);
    let mut seed = wallet.record_state().unwrap().snapshot();
    seed.connection = Some("wallet-ledger".into());
    wallet.record_state().unwrap().replace_seed(seed);
    assert_eq!(
        metadata.model_connection().unwrap().as_deref(),
        Some("wallet-ledger")
    );
    assert!(metadata.retain_without_relations().unwrap().is_none());
}

#[test]
fn bare_view_requires_explicit_metadata_and_preserves_actual_callback_error() {
    let owner = Owner::pending();
    let view = ModelView::borrowed(&owner, |owner| Ok(owner.model_key()));
    let missing = match view.default_wallet_metadata() {
        Err(error) => error,
        Ok(_) => panic!("a key adapter does not imply a default-wallet facet"),
    };
    assert_eq!(missing.kind(), ErrorKind::ModelNotRegistered);
    let failure = Error::runtime("actual metadata key failure");
    let marker = failure.clone();
    let view = view.with_default_wallet_metadata(DefaultWalletMetadata::new(
        move || Err(marker.clone()),
        || Ok("explicit-parent".into()),
        || Ok(Some("explicit-route".into())),
        || Ok(None),
        || Ok(false),
        || Ok(None),
    ));
    assert!(
        view.default_wallet_metadata()
            .unwrap()
            .relation_key()
            .unwrap_err()
            .same_instance(&failure)
    );
    assert!(view.owner_any().is::<Owner>());
}

#[test]
fn wallet_owner_lifecycle_override_is_not_collapsed_to_its_holder_marker() {
    struct Host(HolderRef);
    impl WalletOwner for Host {
        fn model_object(&self) -> Option<&jwallet::cast::ModelObject> {
            Some(self)
        }
        fn holder_ref(&self) -> &HolderRef {
            &self.0
        }
        fn model_exists(&self) -> bool {
            false
        }
    }
    let owner = Host(HolderRef::new("host", WalletKey::Integer(31)));
    assert!(owner.0.model_exists());
    assert!(!ModelOwner::model_exists(&owner));
    let view = ModelInput::holder(&owner).unwrap().into_model().unwrap();
    assert!(
        !view
            .default_wallet_metadata()
            .unwrap()
            .model_exists()
            .unwrap()
    );
}
