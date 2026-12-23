//! Saving wallet cast is distinct from a holder's non-saving default property access.
use crate::{
    Error,
    models::{Wallet, WalletTarget},
};
use std::sync::Arc;
#[derive(Default)]
pub struct CastService;
impl CastService {
    pub async fn get_wallet(
        &self,
        target: WalletTarget<'_>,
        save: bool,
    ) -> Result<Arc<Wallet>, Error> {
        <Self as WalletCast>::get_wallet(self, target, save).await
    }
}
async fn save_selected_wallet(wallet: Arc<Wallet>, save: bool) -> Result<Arc<Wallet>, Error> {
    if save && !wallet.exists() {
        laravel::resolve::<crate::database::DatabaseService>()
            .await
            .map_err(Error::from_framework_transport)?
            .transaction(async || {
                let prior = wallet.key().map(|_| wallet.raw_original("balance"));
                crate::persistence::save_wallet(&wallet).await?;
                let events = laravel::resolve::<crate::events::DispatcherService>()
                    .await
                    .map_err(Error::from_framework_transport)?;
                events.wallet_created(&wallet).await?;
                if prior.is_some_and(|value| value != wallet.raw_original("balance")) {
                    events.restored_balance(&wallet).await?;
                }
                Ok(true)
            })
            .await?;
    }
    Ok(wallet)
}

/// Selected wallet and model facets share one object-safe configured service.
#[async_trait::async_trait]
pub trait WalletCast: Send + Sync {
    fn get_model<'a>(&'a self, input: ModelInput<'a>) -> Result<ModelView<'a>, Error> {
        input.into_model()
    }
    async fn get_holder<'a>(&'a self, input: ModelInput<'a>) -> Result<ModelView<'a>, Error> {
        if let Some(wallet) = input.owner_any().downcast_ref::<Wallet>() {
            let holder = wallet.holder().await?.ok_or_else(|| {
                Error::from_parts(
                    crate::ErrorKind::Type,
                    "Wallet has no holder model",
                    "0",
                    crate::ErrorOrigin::External,
                    None,
                )
            })?;
            self.get_model(ModelInput::from_view(ModelView::owned_payable(holder)))
        } else {
            self.get_model(input)
        }
    }
    async fn get_wallet(&self, target: WalletTarget<'_>, save: bool) -> Result<Arc<Wallet>, Error> {
        let input = match target {
            WalletTarget::Holder(owner) => ModelInput::holder(owner)?,
            WalletTarget::Wallet(wallet) => ModelInput::wallet(wallet),
        };
        let model = self.get_model(input)?;
        let wallet = model.wallet().await?;
        save_selected_wallet(wallet, save).await
    }
}
#[async_trait::async_trait]
impl WalletCast for CastService {}

/// A native owner, independent of PHP class names or reflection.
pub type ModelObject = dyn std::any::Any + Send + Sync;
type WriteWallet<'a> = dyn Fn(Option<Arc<Wallet>>) -> Result<(), Error> + Send + Sync + 'a;
type ReadMorph<'a> = dyn Fn() -> Result<String, Error> + Send + Sync + 'a;
type WalletFuture<'a> =
    std::pin::Pin<Box<dyn std::future::Future<Output = Result<Arc<Wallet>, Error>> + Send + 'a>>;
type ReadWallet<'a> = dyn Fn() -> WalletFuture<'a> + Send + Sync + 'a;
type ReadKey<'a> = dyn Fn() -> Result<Option<crate::state::WalletKey>, Error> + Send + Sync + 'a;
type ReadSlug<'a> = dyn Fn() -> Result<Option<String>, Error> + Send + Sync + 'a;
type ReadExists<'a> = dyn Fn() -> Result<bool, Error> + Send + Sync + 'a;
type RetainOwner<'a> =
    dyn Fn() -> Result<Option<Arc<dyn crate::models::PayableModel>>, Error> + Send + Sync + 'a;

/// Live native relation metadata tied to the same actual owner as a model view.
/// A key, an owned projection, and a saved lifecycle state are independent facts.
#[derive(Clone)]
pub struct DefaultWalletMetadata<'a> {
    relation_key: Arc<ReadKey<'a>>,
    relation_morph: Arc<ReadMorph<'a>>,
    connection: Arc<ReadSlug<'a>>,
    dynamic_slug: Arc<ReadSlug<'a>>,
    exists: Arc<ReadExists<'a>>,
    retain: Arc<RetainOwner<'a>>,
}
impl<'a> DefaultWalletMetadata<'a> {
    /// Bind callbacks to the actual owner; construction performs no reads.
    pub fn new<K, M, C, S, E, R>(
        key: K,
        morph: M,
        connection: C,
        slug: S,
        exists: E,
        retain: R,
    ) -> Self
    where
        K: Fn() -> Result<Option<crate::state::WalletKey>, Error> + Send + Sync + 'a,
        M: Fn() -> Result<String, Error> + Send + Sync + 'a,
        C: Fn() -> Result<Option<String>, Error> + Send + Sync + 'a,
        S: Fn() -> Result<Option<String>, Error> + Send + Sync + 'a,
        E: Fn() -> Result<bool, Error> + Send + Sync + 'a,
        R: Fn() -> Result<Option<Arc<dyn crate::models::PayableModel>>, Error> + Send + Sync + 'a,
    {
        Self {
            relation_key: Arc::new(key),
            relation_morph: Arc::new(morph),
            connection: Arc::new(connection),
            dynamic_slug: Arc::new(slug),
            exists: Arc::new(exists),
            retain: Arc::new(retain),
        }
    }
    pub fn relation_key(&self) -> Result<Option<crate::state::WalletKey>, Error> {
        (self.relation_key)()
    }
    pub fn relation_morph(&self) -> Result<String, Error> {
        (self.relation_morph)()
    }
    pub fn model_connection(&self) -> Result<Option<String>, Error> {
        (self.connection)()
    }
    pub fn dynamic_default_slug(&self) -> Result<Option<String>, Error> {
        (self.dynamic_slug)()
    }
    pub fn model_exists(&self) -> Result<bool, Error> {
        (self.exists)()
    }
    pub fn retain_without_relations(
        &self,
    ) -> Result<Option<Arc<dyn crate::models::PayableModel>>, Error> {
        (self.retain)()
    }
}
fn borrowed_model_metadata<T: crate::models::ModelOwner + ?Sized>(
    owner: &T,
) -> DefaultWalletMetadata<'_> {
    DefaultWalletMetadata::new(
        move || Ok(owner.model_key()),
        move || Ok(owner.holder_ref().kind.clone()),
        move || Ok(owner.model_connection()),
        move || Ok(owner.dynamic_default_slug()),
        move || Ok(owner.model_exists()),
        move || Ok(owner.owned_model()),
    )
}
fn owned_model_metadata<'a, T: crate::models::ModelOwner + ?Sized + 'static>(
    owner: Arc<T>,
) -> DefaultWalletMetadata<'a> {
    let key = owner.clone();
    let morph = owner.clone();
    let connection = owner.clone();
    let slug = owner.clone();
    let exists = owner.clone();
    DefaultWalletMetadata::new(
        move || Ok(key.model_key()),
        move || Ok(morph.holder_ref().kind.clone()),
        move || Ok(connection.model_connection()),
        move || Ok(slug.dynamic_default_slug()),
        move || Ok(exists.model_exists()),
        move || Ok(owner.owned_model()),
    )
}
fn borrowed_wallet_metadata(wallet: &Wallet) -> DefaultWalletMetadata<'_> {
    DefaultWalletMetadata::new(
        move || Ok(wallet.key()),
        move || Ok(wallet.model_identity().morph_name().to_owned()),
        move || {
            Ok(wallet
                .record_state()
                .expect("wallet state")
                .configured_connection())
        },
        || Ok(None),
        move || Ok(wallet.exists()),
        || Ok(None),
    )
}
fn owned_wallet_metadata<'a>(wallet: Arc<Wallet>) -> DefaultWalletMetadata<'a> {
    let key = wallet.clone();
    let morph = wallet.clone();
    let connection = wallet.clone();
    DefaultWalletMetadata::new(
        move || Ok(key.key()),
        move || Ok(morph.model_identity().morph_name().to_owned()),
        move || {
            Ok(connection
                .record_state()
                .expect("wallet state")
                .configured_connection())
        },
        || Ok(None),
        move || Ok(wallet.exists()),
        || Ok(None),
    )
}
#[derive(Clone)]
struct WalletRelationFacet<'a> {
    loaded: Arc<dyn Fn() -> Result<bool, Error> + Send + Sync + 'a>,
    set: Arc<WriteWallet<'a>>,
}
fn borrowed_holder_relation(holder: &crate::models::HolderRef) -> WalletRelationFacet<'_> {
    WalletRelationFacet {
        loaded: Arc::new(move || Ok(holder.wallet_relation_is_loaded())),
        set: Arc::new(move |wallet| {
            holder.set_wallet_relation(wallet);
            Ok(())
        }),
    }
}
fn owned_owner_relation<'a, T: crate::models::ModelOwner + ?Sized + 'static>(
    owner: Arc<T>,
) -> WalletRelationFacet<'a> {
    let loaded = owner.clone();
    WalletRelationFacet {
        loaded: Arc::new(move || Ok(loaded.holder_ref().wallet_relation_is_loaded())),
        set: Arc::new(move |wallet| {
            owner.holder_ref().set_wallet_relation(wallet);
            Ok(())
        }),
    }
}
fn borrowed_wallet_relation(wallet: &Wallet) -> WalletRelationFacet<'_> {
    WalletRelationFacet {
        loaded: Arc::new(move || Ok(wallet.relation_loaded("wallet"))),
        set: Arc::new(move |related| {
            wallet.set_wallet_relation(related);
            Ok(())
        }),
    }
}
fn owned_wallet_relation<'a>(wallet: Arc<Wallet>) -> WalletRelationFacet<'a> {
    let loaded = wallet.clone();
    WalletRelationFacet {
        loaded: Arc::new(move || Ok(loaded.relation_loaded("wallet"))),
        set: Arc::new(move |related| {
            wallet.set_wallet_relation(related);
            Ok(())
        }),
    }
}

enum ModelBacking<'a> {
    Borrowed(&'a ModelObject),
    Owned(Arc<ModelObject>),
}
impl ModelBacking<'_> {
    fn as_any(&self) -> &ModelObject {
        match self {
            Self::Borrowed(owner) => *owner,
            Self::Owned(owner) => owner.as_ref(),
        }
    }
}
/// Borrowed or owned actual model with a live, explicit native key adapter.
pub struct ModelView<'a> {
    owner: ModelBacking<'a>,
    read: Arc<ReadKey<'a>>,
    morph: Option<Arc<ReadMorph<'a>>>,
    wallet: Option<Arc<ReadWallet<'a>>>,
    relation: Option<WalletRelationFacet<'a>>,
    metadata: Option<DefaultWalletMetadata<'a>>,
}
impl<'a> ModelView<'a> {
    pub fn borrowed<T: std::any::Any + Send + Sync>(
        owner: &'a T,
        read: fn(&T) -> Result<Option<crate::state::WalletKey>, Error>,
    ) -> Self {
        Self {
            owner: ModelBacking::Borrowed(owner),
            read: Arc::new(move || read(owner)),
            morph: None,
            wallet: None,
            relation: None,
            metadata: None,
        }
    }
    pub fn owned<T: std::any::Any + Send + Sync>(
        owner: Arc<T>,
        read: fn(&T) -> Result<Option<crate::state::WalletKey>, Error>,
    ) -> Self {
        let retained = owner.clone();
        ModelView {
            owner: ModelBacking::Owned(owner),
            read: Arc::new(move || read(retained.as_ref())),
            morph: None,
            wallet: None,
            relation: None,
            metadata: None,
        }
    }
    fn owned_payable(owner: Arc<dyn crate::models::PayableModel>) -> Self {
        let relation = owned_owner_relation(owner.clone());
        let metadata = owned_model_metadata(owner.clone());
        let key = owner.clone();
        let morph = owner.clone();
        let wallet = owner.clone();
        ModelView {
            owner: ModelBacking::Owned(owner),
            relation: Some(relation),
            metadata: Some(metadata),
            read: Arc::new(move || Ok(key.model_key())),
            morph: Some(Arc::new(move || Ok(morph.holder_ref().kind.clone()))),
            wallet: Some(Arc::new(move || {
                let wallet = wallet.clone();
                Box::pin(async move { owner_wallet(wallet.as_ref()).await })
            })),
        }
    }
    pub fn borrowed_model<T: crate::models::ModelOwner + std::any::Any>(owner: &'a T) -> Self {
        let mut view = Self::borrowed(owner, |owner| Ok(owner.model_key()));
        view.relation = Some(borrowed_holder_relation(owner.holder_ref()));
        view.metadata = Some(borrowed_model_metadata(owner));
        view.morph = Some(Arc::new(move || Ok(owner.holder_ref().kind.clone())));
        view.wallet = Some(Arc::new(move || {
            Box::pin(async move { owner_wallet(owner).await })
        }));
        view
    }
    pub fn owned_model<T: crate::models::ModelOwner + std::any::Any>(owner: Arc<T>) -> Self {
        Self::owned_model_with_morph(owner, |owner| Ok(owner.holder_ref().kind.clone()))
    }
    pub fn owned_model_with_morph<T: crate::models::ModelOwner + std::any::Any>(
        owner: Arc<T>,
        read: fn(&T) -> Result<String, Error>,
    ) -> Self {
        let mut view = ModelView::owned(owner.clone(), |owner| Ok(owner.model_key()));
        view.relation = Some(owned_owner_relation(owner.clone()));
        let morph = owner.clone();
        view.morph = Some(Arc::new(move || read(morph.as_ref())));
        let mut metadata = owned_model_metadata(owner.clone());
        metadata.relation_morph = view
            .morph
            .as_ref()
            .expect("morph callback was installed")
            .clone();
        view.metadata = Some(metadata);
        view.wallet = Some(Arc::new(move || {
            let owner = owner.clone();
            Box::pin(async move { owner_wallet(owner.as_ref()).await })
        }));
        view
    }
    pub fn owned_wallet(wallet: Arc<Wallet>) -> Self {
        let mut view = ModelView::owned(wallet.clone(), |wallet| Ok(wallet.key()));
        view.relation = Some(owned_wallet_relation(wallet.clone()));
        view.metadata = Some(owned_wallet_metadata(wallet.clone()));
        let morph = wallet.clone();
        view.morph = Some(Arc::new(move || {
            Ok(morph.model_identity().morph_name().to_owned())
        }));
        view.wallet = Some(Arc::new(move || {
            let wallet = wallet.clone();
            Box::pin(async move { Ok(wallet) })
        }));
        view
    }
    pub fn morph_kind(&self) -> Result<String, Error> {
        self.morph
            .as_ref()
            .ok_or_else(|| missing_capability("morph identity"))?()
    }
    pub async fn wallet(&self) -> Result<Arc<Wallet>, Error> {
        self.wallet
            .as_ref()
            .ok_or_else(|| missing_capability("wallet relation"))?()
        .await
    }
    pub fn wallet_relation_loaded(&self) -> Result<bool, Error> {
        (self
            .relation
            .as_ref()
            .ok_or_else(|| missing_capability("wallet relation state"))?
            .loaded)()
    }
    pub fn set_wallet_relation(&self, wallet: impl Into<Option<Arc<Wallet>>>) -> Result<(), Error> {
        (self
            .relation
            .as_ref()
            .ok_or_else(|| missing_capability("wallet relation state"))?
            .set)(wallet.into())
    }
    pub fn owner_any(&self) -> &ModelObject {
        self.owner.as_any()
    }
    /// Attach explicit metadata for a custom view, without inspecting its key or type.
    pub fn with_default_wallet_metadata(mut self, metadata: DefaultWalletMetadata<'a>) -> Self {
        self.metadata = Some(metadata);
        self
    }
    pub fn default_wallet_metadata(&self) -> Result<&DefaultWalletMetadata<'a>, Error> {
        self.metadata
            .as_ref()
            .ok_or_else(|| missing_capability("default-wallet metadata"))
    }
    pub fn key(&self) -> Result<Option<crate::state::WalletKey>, Error> {
        (self.read)()
    }
}
/// Explicit model inputs. Product uses its existing live host-model adapter;
/// other native types supply their own typed key reader. Unbound objects reject.
pub struct ModelInput<'a> {
    owner: ModelBacking<'a>,
    read: Option<Arc<ReadKey<'a>>>,
    morph: Option<Arc<ReadMorph<'a>>>,
    wallet: Option<Arc<ReadWallet<'a>>>,
    relation: Option<WalletRelationFacet<'a>>,
    metadata: Option<DefaultWalletMetadata<'a>>,
}
impl<'a> ModelInput<'a> {
    pub fn native<T: std::any::Any + Send + Sync>(
        owner: &'a T,
        read: fn(&T) -> Result<Option<crate::state::WalletKey>, Error>,
    ) -> Self {
        Self::from_view(ModelView::borrowed(owner, read))
    }
    /// A general native model opts in with its actual object and typed live facets.
    pub fn model<T: crate::models::ModelOwner + ?Sized>(owner: &'a T) -> Result<Self, Error> {
        let actual = owner
            .model_object()
            .ok_or_else(|| missing_capability("native owner projection"))?;
        Ok(Self {
            owner: ModelBacking::Borrowed(actual),
            metadata: Some(borrowed_model_metadata(owner)),
            relation: Some(borrowed_holder_relation(owner.holder_ref())),
            read: Some(Arc::new(move || Ok(owner.model_key()))),
            morph: Some(Arc::new(move || Ok(owner.holder_ref().kind.clone()))),
            wallet: Some(Arc::new(move || {
                Box::pin(async move { owner_wallet(owner).await })
            })),
        })
    }
    pub fn product(product: &'a dyn crate::product::Product) -> Self {
        Self {
            owner: ModelBacking::Borrowed(product),
            metadata: Some(borrowed_model_metadata(product)),
            relation: Some(borrowed_holder_relation(
                crate::models::WalletOwner::holder_ref(product),
            )),
            read: Some(Arc::new(move || {
                Ok(crate::models::WalletOwner::model_key(product))
            })),
            morph: Some(Arc::new(move || {
                Ok(crate::models::WalletOwner::holder_ref(product).kind.clone())
            })),
            wallet: Some(Arc::new(move || {
                Box::pin(async move { owner_wallet(&BorrowedOwner(product)).await })
            })),
        }
    }
    /// A host WalletOwner opts in through model_object() returning its actual Self.
    pub fn holder(owner: &'a dyn crate::models::WalletOwner) -> Result<Self, Error> {
        let actual = crate::models::WalletOwner::model_object(owner)
            .ok_or_else(|| missing_capability("native owner projection"))?;
        Ok(Self {
            owner: ModelBacking::Borrowed(actual),
            metadata: Some(borrowed_model_metadata(owner)),
            relation: Some(borrowed_holder_relation(
                crate::models::WalletOwner::holder_ref(owner),
            )),
            read: Some(Arc::new(move || {
                Ok(crate::models::WalletOwner::model_key(owner))
            })),
            morph: Some(Arc::new(move || {
                Ok(crate::models::WalletOwner::holder_ref(owner).kind.clone())
            })),
            wallet: Some(Arc::new(move || {
                Box::pin(async move { owner_wallet(&BorrowedOwner(owner)).await })
            })),
        })
    }
    pub fn wallet(wallet: &'a Wallet) -> Self {
        let mut view = ModelView::borrowed(wallet, |wallet| Ok(wallet.key()));
        view.relation = Some(borrowed_wallet_relation(wallet));
        view.metadata = Some(borrowed_wallet_metadata(wallet));
        view.morph = Some(Arc::new(move || {
            Ok(wallet.model_identity().morph_name().to_owned())
        }));
        view.wallet = Some(Arc::new(move || {
            Box::pin(async move { Ok(Arc::new(wallet.shared_handle())) })
        }));
        Self::from_view(view)
    }
    pub fn unbound<T: std::any::Any + Send + Sync>(owner: &'a T) -> Self {
        Self {
            owner: ModelBacking::Borrowed(owner),
            read: None,
            morph: None,
            wallet: None,
            relation: None,
            metadata: None,
        }
    }
    pub fn from_view(view: ModelView<'a>) -> Self {
        Self {
            owner: view.owner,
            read: Some(view.read),
            morph: view.morph,
            wallet: view.wallet,
            relation: view.relation,
            metadata: view.metadata,
        }
    }
    pub fn owner_any(&self) -> &ModelObject {
        self.owner.as_any()
    }
    pub fn into_model(self) -> Result<ModelView<'a>, Error> {
        let read = self.read.ok_or_else(|| {
            Error::from_parts(
                crate::ErrorKind::ModelNotRegistered,
                "Model input has no native model adapter",
                "0",
                crate::ErrorOrigin::Infrastructure,
                None,
            )
        })?;
        Ok(ModelView {
            owner: self.owner,
            read,
            morph: self.morph,
            wallet: self.wallet,
            relation: self.relation,
            metadata: self.metadata,
        })
    }
}
impl CastService {
    pub fn get_model<'a>(&'a self, input: ModelInput<'a>) -> Result<ModelView<'a>, Error> {
        input.into_model()
    }
    pub async fn get_holder<'a>(&'a self, input: ModelInput<'a>) -> Result<ModelView<'a>, Error> {
        <Self as WalletCast>::get_holder(self, input).await
    }
}

fn missing_capability(name: &str) -> Error {
    Error::from_parts(
        crate::ErrorKind::ModelNotRegistered,
        format!("Native model adapter has no {name} capability"),
        "0",
        crate::ErrorOrigin::Infrastructure,
        None,
    )
}
async fn owner_wallet(
    owner: &(impl crate::models::ModelOwner + ?Sized),
) -> Result<Arc<Wallet>, Error> {
    laravel::resolve::<crate::wallet::WalletService>()
        .await
        .map_err(Error::from_framework_transport)?
        .wallet_for_owner(owner)
        .await
}
struct BorrowedOwner<'a>(&'a dyn crate::models::WalletOwner);
impl crate::models::ModelOwner for BorrowedOwner<'_> {
    fn model_object(&self) -> Option<&ModelObject> {
        crate::models::WalletOwner::model_object(self.0)
    }

    fn holder_ref(&self) -> &crate::models::HolderRef {
        crate::models::WalletOwner::holder_ref(self.0)
    }
    fn model_key(&self) -> Option<crate::state::WalletKey> {
        crate::models::WalletOwner::model_key(self.0)
    }
    fn model_exists(&self) -> bool {
        crate::models::WalletOwner::model_exists(self.0)
    }
    fn model_connection(&self) -> Option<String> {
        crate::models::WalletOwner::model_connection(self.0)
    }
    fn owned_model(&self) -> Option<Arc<dyn crate::models::PayableModel>> {
        crate::models::WalletOwner::owned_model(self.0)
    }
    fn dynamic_default_slug(&self) -> Option<String> {
        crate::models::WalletOwner::dynamic_default_slug(self.0)
    }
}
