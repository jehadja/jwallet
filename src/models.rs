//! Configured record projections and live wallet and ledger model state.
pub struct Wallet {
    _record: std::sync::Arc<dyn crate::records::WalletRecord>,
    identity: std::sync::Arc<crate::records::ModelIdentity>,
    relations: std::sync::Arc<std::sync::Mutex<WalletRelations>>,
}
#[derive(Default)]
struct WalletRelations {
    // Explicit manual bookkeeper adjustments and projector overrides may differ
    // from SQL. They expire as soon as either side of the pair changes.
    balance_override: Option<(String, String)>,
    holder: Option<Option<std::sync::Arc<dyn PayableModel>>>,
    transactions: Option<Vec<std::sync::Arc<Transaction>>>,
    wallet: Option<Option<std::sync::Arc<Wallet>>>,
}
impl Default for Wallet {
    fn default() -> Self {
        Self::from_record(std::sync::Arc::new(
            crate::records::BaseWalletRecord::default(),
        ))
    }
}
pub struct Transaction {
    _record: std::sync::Arc<dyn crate::records::TransactionRecord>,
    relations: std::sync::Mutex<TransactionRelations>,
}
#[derive(Default)]
struct TransactionRelations {
    wallet: Option<Option<std::sync::Arc<Wallet>>>,
    payable: Option<Option<std::sync::Arc<dyn PayableModel>>>,
}
impl Default for Transaction {
    fn default() -> Self {
        Self::from_record(std::sync::Arc::new(
            crate::records::BaseTransactionRecord::default(),
        ))
    }
}
pub struct Transfer {
    _record: std::sync::Arc<dyn crate::records::TransferRecord>,
    relations: std::sync::Mutex<transfer::TransferRelations>,
}
impl Default for Transfer {
    fn default() -> Self {
        Self::from_record(std::sync::Arc::new(
            crate::records::BaseTransferRecord::default(),
        ))
    }
}

/// Canonical holder identity supplied by a real host model adapter.
#[derive(Clone)]
pub struct HolderRef {
    pub kind: String,
    pub key: Option<crate::state::WalletKey>,
    instance: std::sync::Arc<()>,
    exists: std::sync::Arc<std::sync::atomic::AtomicBool>,
    connection: std::sync::Arc<std::sync::RwLock<Option<String>>>,
    cached_wallet: std::sync::Arc<std::sync::Mutex<Option<Option<std::sync::Arc<Wallet>>>>>,
    named_wallets: std::sync::Arc<std::sync::Mutex<NamedWalletState>>,
}

pub(crate) enum CachedWallet {
    Unloaded,
    Null,
    Loaded(std::sync::Arc<Wallet>),
}

#[derive(Default)]
struct NamedWalletState {
    cached: indexmap::IndexMap<String, std::sync::Arc<Wallet>>,
    loaded: Option<Vec<std::sync::Arc<Wallet>>>,
}

impl std::fmt::Debug for HolderRef {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("HolderRef")
            .field("kind", &self.kind)
            .field("key", &self.key)
            .field("instance_id", &self.instance_id())
            .finish_non_exhaustive()
    }
}
impl PartialEq for HolderRef {
    fn eq(&self, other: &Self) -> bool {
        self.kind == other.kind && self.key == other.key
    }
}
impl Eq for HolderRef {}

/// General model identity/policy used by model-based relation and creation APIs.
pub trait ModelOwner: Send + Sync {
    /// Actual native model object for configured casts; adapters opt in explicitly.
    fn model_object(&self) -> Option<&crate::cast::ModelObject> {
        None
    }

    /// Owned relation-free host projection, avoiding a wallet/owner reference cycle.
    fn owned_model(&self) -> Option<std::sync::Arc<dyn PayableModel>> {
        None
    }
    fn holder_ref(&self) -> &HolderRef;
    fn model_key(&self) -> Option<crate::state::WalletKey> {
        self.holder_ref().key.clone()
    }
    /// Actual host lifecycle state, independent of a present or absent key.
    fn model_exists(&self) -> bool {
        self.holder_ref().model_exists()
    }
    fn model_connection(&self) -> Option<String> {
        self.holder_ref().model_connection()
    }
    fn dynamic_default_slug(&self) -> Option<String> {
        None
    }
}

/// Source holder policy; custom models supply their actual dynamic-slug method.
pub trait WalletOwner: Send + Sync {
    /// Actual native model object for configured casts; adapters opt in explicitly.
    fn model_object(&self) -> Option<&crate::cast::ModelObject> {
        None
    }

    fn owned_model(&self) -> Option<std::sync::Arc<dyn PayableModel>> {
        None
    }
    fn discount(&self) -> Option<&dyn crate::product::Discount> {
        None
    }
    fn minimal_taxable(&self) -> Option<&dyn crate::product::MinimalTaxable> {
        None
    }
    fn maximal_taxable(&self) -> Option<&dyn crate::product::MaximalTaxable> {
        None
    }
    fn merchant_fee_deductible(&self) -> Option<&dyn crate::product::MerchantFeeDeductible> {
        None
    }
    fn taxable(&self) -> Option<&dyn crate::product::Taxable> {
        if let Some(capability) = self.minimal_taxable() {
            Some(capability)
        } else if let Some(capability) = self.maximal_taxable() {
            Some(capability)
        } else if let Some(capability) = self.merchant_fee_deductible() {
            Some(capability)
        } else {
            None
        }
    }

    fn holder_ref(&self) -> &HolderRef;
    fn model_key(&self) -> Option<crate::state::WalletKey> {
        self.holder_ref().key.clone()
    }
    /// Actual host lifecycle state, independent of a present or absent key.
    fn model_exists(&self) -> bool {
        self.holder_ref().model_exists()
    }
    fn model_connection(&self) -> Option<String> {
        self.holder_ref().model_connection()
    }
    fn customer(&self) -> Option<&dyn crate::product::Customer> {
        None
    }
    fn dynamic_default_slug(&self) -> Option<String> {
        None
    }
}

impl crate::product::Customer for Wallet {
    fn wallet_target(&self) -> WalletTarget<'_> {
        WalletTarget::Wallet(self)
    }
}

/// Preserve whether source operations target a holder or a particular wallet.
#[derive(Clone, Copy)]
pub enum WalletTarget<'a> {
    Holder(&'a dyn WalletOwner),
    Wallet(&'a Wallet),
}
impl ModelOwner for HolderRef {
    fn model_object(&self) -> Option<&crate::cast::ModelObject> {
        Some(self)
    }
    fn holder_ref(&self) -> &HolderRef {
        self
    }
}
impl<T: WalletOwner + ?Sized> ModelOwner for T {
    fn model_object(&self) -> Option<&crate::cast::ModelObject> {
        WalletOwner::model_object(self)
    }
    fn owned_model(&self) -> Option<std::sync::Arc<dyn PayableModel>> {
        WalletOwner::owned_model(self)
    }
    fn holder_ref(&self) -> &HolderRef {
        WalletOwner::holder_ref(self)
    }
    fn dynamic_default_slug(&self) -> Option<String> {
        WalletOwner::dynamic_default_slug(self)
    }
    fn model_key(&self) -> Option<crate::state::WalletKey> {
        WalletOwner::model_key(self)
    }
    fn model_exists(&self) -> bool {
        WalletOwner::model_exists(self)
    }
    fn model_connection(&self) -> Option<String> {
        WalletOwner::model_connection(self)
    }
}

impl HolderRef {
    /// Create an adapter handle once for each real host model instance.
    /// The host must already exist: this constructor explicitly marks it saved.
    /// Use `unsaved_with_key` for an assigned key that has not been persisted.
    /// Clone the handle for repeated accesses; reloads create a new handle.
    pub fn new(kind: impl Into<String>, key: crate::state::WalletKey) -> Self {
        Self {
            kind: kind.into(),
            key: Some(key),
            instance: std::sync::Arc::new(()),
            exists: std::sync::Arc::new(std::sync::atomic::AtomicBool::new(true)),
            connection: std::sync::Arc::default(),
            cached_wallet: std::sync::Arc::default(),
            named_wallets: std::sync::Arc::default(),
        }
    }

    pub fn unsaved(kind: impl Into<String>) -> Self {
        Self {
            kind: kind.into(),
            key: None,
            instance: std::sync::Arc::new(()),
            exists: std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)),
            connection: std::sync::Arc::default(),
            cached_wallet: std::sync::Arc::default(),
            named_wallets: std::sync::Arc::default(),
        }
    }

    /// An assigned key does not imply that the host row exists.
    pub fn unsaved_with_key(kind: impl Into<String>, key: crate::state::WalletKey) -> Self {
        let holder = Self::new(kind, key);
        holder.mark_exists(false);
        holder
    }
    pub fn model_exists(&self) -> bool {
        self.exists.load(std::sync::atomic::Ordering::SeqCst)
    }
    /// Update the explicit host lifecycle marker shared by clones of this handle.
    pub fn mark_exists(&self, exists: bool) {
        self.exists
            .store(exists, std::sync::atomic::Ordering::SeqCst);
    }

    /// Explicit host route; absence allows the related prototype/default route.
    pub fn model_connection(&self) -> Option<String> {
        self.connection
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
    }
    pub fn set_model_connection(&self, connection: Option<String>) {
        *self
            .connection
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = connection;
    }

    /// Model allocation identity is distinct from matching database keys.
    pub fn same_instance(&self, other: &Self) -> bool {
        std::sync::Arc::ptr_eq(&self.instance, &other.instance)
    }

    /// Stable across clones while this model-instance handle remains alive.
    pub fn instance_id(&self) -> usize {
        std::sync::Arc::as_ptr(&self.instance) as usize
    }

    pub fn get_cached_wallet(&self) -> Option<std::sync::Arc<Wallet>> {
        self.cached_wallet
            .lock()
            .expect("wallet relation cache lock is not poisoned")
            .clone()
            .flatten()
    }

    pub fn cache_wallet_if_absent(
        &self,
        candidate: std::sync::Arc<Wallet>,
    ) -> std::sync::Arc<Wallet> {
        let mut cached = self
            .cached_wallet
            .lock()
            .expect("wallet relation cache lock is not poisoned");
        if let Some(Some(existing)) = cached.as_ref() {
            let existing = existing.clone();
            drop(cached);
            return existing;
        }
        *cached = Some(Some(candidate.clone()));
        candidate
    }

    pub fn forget_cached_wallet(&self) {
        let previous = self
            .cached_wallet
            .lock()
            .expect("wallet relation cache lock is not poisoned")
            .take();
        drop(previous);
    }

    /// Set the actual native wallet relation, retaining loaded-null separately from unloaded.
    pub fn set_wallet_relation(&self, wallet: Option<std::sync::Arc<Wallet>>) {
        *self
            .cached_wallet
            .lock()
            .expect("wallet relation cache lock is not poisoned") = Some(wallet);
    }

    pub fn wallet_relation_is_loaded(&self) -> bool {
        self.cached_wallet
            .lock()
            .expect("wallet relation cache lock is not poisoned")
            .is_some()
    }

    pub(crate) fn wallet_relation_state(&self) -> CachedWallet {
        match self
            .cached_wallet
            .lock()
            .expect("wallet relation cache lock is not poisoned")
            .clone()
        {
            None => CachedWallet::Unloaded,
            Some(None) => CachedWallet::Null,
            Some(Some(wallet)) => CachedWallet::Loaded(wallet),
        }
    }

    pub(crate) fn named_wallet(&self, slug: &str) -> Option<std::sync::Arc<Wallet>> {
        self.named_wallets
            .lock()
            .expect("named wallet cache lock is not poisoned")
            .cached
            .get(slug)
            .cloned()
    }
    pub(crate) fn cache_named_wallet(&self, wallet: std::sync::Arc<Wallet>) {
        let slug = wallet.slug();
        let previous = self
            .named_wallets
            .lock()
            .expect("named wallet cache lock is not poisoned")
            .cached
            .insert(slug, wallet);
        drop(previous);
    }
    pub(crate) fn loaded_named_wallets(&self) -> Option<Vec<std::sync::Arc<Wallet>>> {
        self.named_wallets
            .lock()
            .expect("named wallet cache lock is not poisoned")
            .loaded
            .clone()
    }
    pub(crate) fn set_loaded_named_wallets(&self, wallets: Vec<std::sync::Arc<Wallet>>) {
        let previous = self
            .named_wallets
            .lock()
            .expect("named wallet cache lock is not poisoned")
            .loaded
            .replace(wallets);
        drop(previous);
    }
    pub(crate) fn prime_named_wallets(&self) {
        let loaded = {
            let state = self
                .named_wallets
                .lock()
                .expect("named wallet cache lock is not poisoned");
            if !state.cached.is_empty() {
                return;
            }
            state.loaded.clone()
        };
        if let Some(loaded) = loaded {
            for wallet in loaded {
                self.cache_named_wallet(wallet);
            }
        }
    }
    pub(crate) fn wallet_relation_loaded(&self, relation: &str) -> bool {
        match relation {
            "wallet" => self.wallet_relation_is_loaded(),
            "wallets" => self
                .named_wallets
                .lock()
                .expect("named wallet cache lock is not poisoned")
                .loaded
                .is_some(),
            _ => false,
        }
    }
}

impl Wallet {
    pub async fn gift(
        &self,
        to: WalletTarget<'_>,
        _product: &dyn crate::product::Product,
        _force: bool,
    ) -> Result<std::sync::Arc<Transfer>, crate::Error> {
        laravel::resolve::<crate::gift::GiftService>()
            .await
            .map_err(crate::Error::from_framework_transport)?
            .gift(self, to, _product, _force)
            .await
    }
    pub async fn safe_gift(
        &self,
        to: WalletTarget<'_>,
        _product: &dyn crate::product::Product,
        _force: bool,
    ) -> Result<Option<std::sync::Arc<Transfer>>, crate::Error> {
        laravel::resolve::<crate::gift::GiftService>()
            .await
            .map_err(crate::Error::from_framework_transport)?
            .safe_gift(self, to, _product, _force)
            .await
    }
    pub async fn force_gift(
        &self,
        to: WalletTarget<'_>,
        _product: &dyn crate::product::Product,
    ) -> Result<std::sync::Arc<Transfer>, crate::Error> {
        laravel::resolve::<crate::gift::GiftService>()
            .await
            .map_err(crate::Error::from_framework_transport)?
            .force_gift(self, to, _product)
            .await
    }

    pub fn relation_loaded(&self, relation: &str) -> bool {
        let relations = self
            .relations
            .lock()
            .expect("wallet relation lock is not poisoned");
        match relation {
            "wallet" => relations.wallet.is_some(),
            "holder" => relations.holder.is_some(),
            "walletTransactions" => relations.transactions.is_some(),
            _ => false,
        }
    }
    pub fn set_wallet_relation(&self, wallet: impl Into<Option<std::sync::Arc<Wallet>>>) {
        self.relations
            .lock()
            .expect("wallet relation lock is not poisoned")
            .wallet = Some(wallet.into());
    }

    pub fn created_at(&self) -> Option<laravel::time::ZonedDateTime> {
        crate::persistence::lifecycle::date_attribute(self._record.state().attribute("created_at"))
    }
    pub fn updated_at(&self) -> Option<laravel::time::ZonedDateTime> {
        crate::persistence::lifecycle::date_attribute(self._record.state().attribute("updated_at"))
    }
    pub fn get_table(&self) -> String {
        self._record
            .state()
            .stored_table()
            .filter(|name| !name.is_empty())
            .unwrap_or_else(crate::persistence::wallet_table)
    }
    pub async fn holder(&self) -> Result<Option<std::sync::Arc<dyn PayableModel>>, crate::Error> {
        if let Some(holder) = self
            .relations
            .lock()
            .expect("wallet relation lock is not poisoned")
            .holder
            .clone()
        {
            return Ok(holder);
        }
        let holder = if let Some(key) = self.holder_key() {
            laravel::resolve::<dyn PayableModelResolver>()
                .await
                .map_err(crate::Error::from_framework_transport)?
                .load_on(
                    &self.holder_type(),
                    &key,
                    self._record.state().configured_connection().as_deref(),
                )
                .await?
        } else {
            None
        };
        self.relations
            .lock()
            .expect("wallet relation lock is not poisoned")
            .holder = Some(holder.clone());
        Ok(holder)
    }
    pub(crate) async fn load_wallet_transactions(&self) -> Result<(), crate::Error> {
        let transactions = self.wallet_transactions().await?.get().await?;
        self.relations
            .lock()
            .expect("wallet relation lock is not poisoned")
            .transactions = Some(transactions);
        Ok(())
    }
    pub fn currency(&self) -> String {
        self.meta()
            .and_then(|meta| {
                meta.get("currency")
                    .and_then(serde_json::Value::as_str)
                    .map(str::to_owned)
            })
            .unwrap_or_else(|| self.slug().to_uppercase())
    }
    pub fn holder_type(&self) -> String {
        text_attribute(self._record.state().attribute("holder_type"))
    }
    pub async fn exchange(
        &self,
        to: WalletTarget<'_>,
        amount: impl Into<crate::MinorAmount>,
        extra: Option<crate::transfer::TransferExtra>,
    ) -> Result<std::sync::Arc<Transfer>, crate::Error> {
        laravel::resolve::<crate::wallet::WalletService>()
            .await
            .map_err(crate::Error::from_framework_transport)?
            .exchange_operation(self, to, amount.into(), extra, false)
            .await
    }
    pub async fn safe_exchange(
        &self,
        to: WalletTarget<'_>,
        amount: impl Into<crate::MinorAmount>,
        extra: Option<crate::transfer::TransferExtra>,
    ) -> Result<Option<std::sync::Arc<Transfer>>, crate::Error> {
        match self.exchange(to, amount, extra).await {
            Ok(transfer) => Ok(Some(transfer)),
            Err(error) if error.can_suppress() => Ok(None),
            Err(error) => Err(error),
        }
    }
    pub async fn force_exchange(
        &self,
        to: WalletTarget<'_>,
        amount: impl Into<crate::MinorAmount>,
        extra: Option<crate::transfer::TransferExtra>,
    ) -> Result<std::sync::Arc<Transfer>, crate::Error> {
        laravel::resolve::<crate::wallet::WalletService>()
            .await
            .map_err(crate::Error::from_framework_transport)?
            .exchange_operation(self, to, amount.into(), extra, true)
            .await
    }

    pub fn force_fill(&self, attributes: crate::records::Attributes) -> Result<(), crate::Error> {
        for (name, value) in attributes {
            if name == "name"
                && let crate::records::AttributeValue::Text(name) = value
            {
                self.set_name(&name)?;
                continue;
            }
            self._record.state().set_attribute(&name, value);
        }
        Ok(())
    }
    pub fn raw_original(&self, attribute: &str) -> Option<crate::records::AttributeValue> {
        self._record.state().original_attribute(attribute)
    }
    pub async fn delete(&self) -> Result<bool, crate::Error> {
        crate::persistence::lifecycle::delete_wallet(self, false).await
    }
    pub fn deleted_at(&self) -> Option<laravel::time::ZonedDateTime> {
        crate::persistence::lifecycle::date_attribute(self._record.state().attribute("deleted_at"))
    }
    pub async fn save_quietly(&self) -> Result<bool, crate::Error> {
        laravel::resolve::<crate::wallet::WalletService>()
            .await
            .map_err(crate::Error::from_framework_transport)?
            .wallet_save(self, true)
            .await
    }
    pub fn set_uuid(&self, uuid: String) -> Result<(), crate::Error> {
        self._record
            .state()
            .set_attribute("uuid", crate::records::AttributeValue::Text(uuid));
        Ok(())
    }
    pub fn holder_key(&self) -> Option<crate::state::WalletKey> {
        key_attribute(self._record.state().attribute("holder_id"))
    }
    pub fn is_same(&self, other: Option<&Wallet>) -> bool {
        other.is_some_and(|other| {
            self.key() == other.key()
                && self.get_table() == other.get_table()
                && self._record.state().configured_connection()
                    == other._record.state().configured_connection()
        })
    }

    pub fn from_record(record: std::sync::Arc<dyn crate::records::WalletRecord>) -> Self {
        let identity = std::sync::Arc::new(record.model_identity());
        Self {
            _record: record,
            identity,
            relations: std::sync::Arc::default(),
        }
    }
    pub(crate) fn set_balance_override(&self, value: Option<(String, String)>) {
        self.relations
            .lock()
            .expect("wallet relations")
            .balance_override = value;
    }
    pub(crate) fn logical_balance(&self, stored: &str, cached: &str) -> String {
        let mut relations = self.relations.lock().expect("wallet relations");
        if let Some((sql, logical)) = &relations.balance_override {
            if sql == stored && logical == cached {
                return logical.clone();
            }
            relations.balance_override = None;
        }
        stored.to_owned()
    }
    pub(crate) fn shared_handle(&self) -> Self {
        Self {
            _record: self._record.clone(),
            identity: self.identity.clone(),
            relations: self.relations.clone(),
        }
    }
    pub fn model_identity(&self) -> &crate::records::ModelIdentity {
        &self.identity
    }
    pub(crate) fn with_model_identity(
        mut self,
        identity: crate::records::ModelIdentity,
    ) -> Result<Self, crate::Error> {
        if identity.type_id() != self._record.as_any().type_id() {
            return Err(crate::Error::from_parts(
                crate::ErrorKind::ModelNotRegistered,
                "Configured wallet model identity does not match the actual record",
                "0",
                crate::ErrorOrigin::Infrastructure,
                None,
            ));
        }
        self.identity = std::sync::Arc::new(identity);
        Ok(self)
    }
    pub fn record<T: std::any::Any>(&self) -> Option<&T> {
        self._record.as_any().downcast_ref::<T>()
    }
    pub fn record_state(&self) -> Option<&std::sync::Arc<crate::records::WalletRecordState>> {
        Some(self._record.state())
    }

    pub async fn force_withdraw(
        &self,
        amount: impl Into<crate::MinorAmount>,
        meta: Option<crate::Metadata>,
        confirmed: bool,
    ) -> Result<std::sync::Arc<Transaction>, crate::Error> {
        laravel::resolve::<crate::wallet::WalletService>()
            .await
            .map_err(crate::Error::from_framework_transport)?
            .wallet_withdraw(self, amount.into(), meta, confirmed, true)
            .await
    }

    pub async fn deposit(
        &self,
        amount: impl Into<crate::MinorAmount>,
        meta: Option<crate::Metadata>,
        confirmed: bool,
    ) -> Result<std::sync::Arc<Transaction>, crate::Error> {
        laravel::resolve::<crate::wallet::WalletService>()
            .await
            .map_err(crate::Error::from_framework_transport)?
            .wallet_deposit(self, amount.into(), meta, confirmed)
            .await
    }
    pub async fn withdraw(
        &self,
        amount: impl Into<crate::MinorAmount>,
        meta: Option<crate::Metadata>,
        confirmed: bool,
    ) -> Result<std::sync::Arc<Transaction>, crate::Error> {
        laravel::resolve::<crate::wallet::WalletService>()
            .await
            .map_err(crate::Error::from_framework_transport)?
            .wallet_withdraw(self, amount.into(), meta, confirmed, false)
            .await
    }
    /// Payable-owner relation, distinct from the wallet-ID relation.
    pub async fn transactions(&self) -> Result<TransactionQuery, crate::Error> {
        let cast = laravel::resolve::<dyn crate::cast::WalletCast>()
            .await
            .map_err(crate::Error::from_framework_transport)?;
        let holder = cast
            .get_holder(crate::cast::ModelInput::wallet(self))
            .await?;
        let mut query = TransactionQuery::for_payable(holder.morph_kind()?, holder.key()?);
        if let Ok(metadata) = holder.default_wallet_metadata() {
            query.parent_connection = metadata.model_connection()?;
        }
        Ok(query)
    }
    pub async fn wallet_transactions(&self) -> Result<TransactionQuery, crate::Error> {
        let cast = laravel::resolve::<dyn crate::cast::WalletCast>()
            .await
            .map_err(crate::Error::from_framework_transport)?;
        let wallet = cast.get_wallet(WalletTarget::Wallet(self), false).await?;
        let mut query = TransactionQuery::for_wallet(wallet.key());
        query.parent_connection = wallet
            .record_state()
            .expect("wallet state")
            .configured_connection();
        Ok(query)
    }
    pub fn exists(&self) -> bool {
        self._record.state().exists()
    }
    pub async fn balance(&self) -> Result<String, crate::Error> {
        let service = laravel::resolve::<crate::wallet::WalletService>()
            .await
            .map_err(crate::Error::from_framework_transport)?;
        let wallet = service.selected_model_wallet(self, false).await?;
        service.wallet_balance(&wallet).await
    }
    pub async fn balance_int(&self) -> Result<i64, crate::Error> {
        let service = laravel::resolve::<crate::wallet::WalletService>()
            .await
            .map_err(crate::Error::from_framework_transport)?;
        let wallet = service.selected_model_wallet(self, false).await?;
        service.wallet_balance_int(&wallet).await
    }
    pub async fn balance_float(&self) -> Result<String, crate::Error> {
        let service = laravel::resolve::<crate::wallet::WalletService>()
            .await
            .map_err(crate::Error::from_framework_transport)?;
        let wallet = service.selected_model_wallet(self, false).await?;
        service.wallet_balance_float(&wallet).await
    }
    pub async fn balance_float_num(&self) -> Result<f64, crate::Error> {
        let service = laravel::resolve::<crate::wallet::WalletService>()
            .await
            .map_err(crate::Error::from_framework_transport)?;
        let wallet = service.selected_model_wallet(self, false).await?;
        service.wallet_balance_float_num(&wallet).await
    }
    pub fn name(&self) -> String {
        text_attribute(self._record.state().attribute("name"))
    }
    pub fn slug(&self) -> String {
        text_attribute(self._record.state().attribute("slug"))
    }
    pub fn set_name(&self, name: &str) -> Result<(), crate::Error> {
        use laravel::str::Str;
        let state = self._record.state();
        state.set_attribute("name", crate::records::AttributeValue::Text(name.into()));
        if !state.exists() && state.attribute("slug").is_none() {
            state.set_attribute("slug", crate::records::AttributeValue::Text(name.slug()));
        }
        Ok(())
    }
    pub fn unset_attribute(&self, name: &str) -> Result<(), crate::Error> {
        self._record.state().remove_attribute(name);
        Ok(())
    }
    pub fn meta(&self) -> Option<crate::Metadata> {
        json_attribute(self._record.state().attribute("meta"))
    }
    pub fn set_meta(&self, meta: Option<crate::Metadata>) -> Result<(), crate::Error> {
        self._record.state().set_attribute(
            "meta",
            meta.map_or(
                crate::records::AttributeValue::Null,
                crate::records::AttributeValue::Json,
            ),
        );
        Ok(())
    }
    pub fn set_decimal_places(&self, places: i64) -> Result<(), crate::Error> {
        self._record.state().set_attribute(
            "decimal_places",
            crate::records::AttributeValue::Integer(places),
        );
        Ok(())
    }
    pub fn decimal_places(&self) -> i64 {
        match self._record.state().attribute("decimal_places") {
            Some(crate::records::AttributeValue::Integer(value)) => value,
            _ => 0,
        }
    }
    pub fn credit(&self) -> String {
        self.meta()
            .and_then(|meta| {
                meta.get("credit").and_then(|credit| match credit {
                    serde_json::Value::String(value) => Some(value.clone()),
                    serde_json::Value::Number(value) => Some(value.to_string()),
                    _ => None,
                })
            })
            .unwrap_or_else(|| "0".to_owned())
    }
    pub async fn save(&self) -> Result<bool, crate::Error> {
        laravel::resolve::<crate::wallet::WalletService>()
            .await
            .map_err(crate::Error::from_framework_transport)?
            .wallet_save(self, false)
            .await
    }
    pub async fn save_or_fail(&self) -> Result<bool, crate::Error> {
        laravel::resolve::<crate::wallet::WalletService>()
            .await
            .map_err(crate::Error::from_framework_transport)?
            .wallet_save(self, false)
            .await
    }
    pub async fn force_delete(&self) -> Result<bool, crate::Error> {
        crate::persistence::lifecycle::delete_wallet(self, true).await
    }
    pub async fn refresh(
        self: &std::sync::Arc<Self>,
    ) -> Result<std::sync::Arc<Self>, crate::Error> {
        crate::persistence::wallet_reload(self).await?;
        Ok(self.clone())
    }
    pub async fn available_balance(&self) -> Result<String, crate::Error> {
        let math = laravel::resolve::<dyn crate::math::MathOperations>()
            .await
            .map_err(crate::Error::from_framework_transport)?;
        math.round(
            self.wallet_transactions()
                .await?
                .where_confirmed(true)
                .sum_amount()
                .await?,
            0,
        )
    }
    pub async fn refresh_balance(&self) -> Result<bool, crate::Error> {
        let atomic = laravel::resolve::<crate::atomic::AtomicService>()
            .await
            .map_err(crate::Error::from_framework_transport)?;
        let math = laravel::resolve::<dyn crate::math::MathOperations>()
            .await
            .map_err(crate::Error::from_framework_transport)?;
        let regulator: std::sync::Arc<crate::regulator::RegulatorService> =
            laravel::resolve::<crate::regulator::RegulatorService>()
                .await
                .map_err(crate::Error::from_framework_transport)?
                .into();
        atomic
            .block(WalletTarget::Wallet(self), async || {
                let observed = self.balance().await?;
                let balance = self.available_balance().await?;
                if math.compare(observed.into(), balance.clone().into())? == 0 {
                    return Ok(true);
                }
                // Source sync changes the original wallet, independently of the selected read wallet.
                let current = regulator.amount(self).await?;
                let delta = math.sub(balance.clone().into(), current.into(), Some(0))?;
                regulator.stage(self, delta).await?;
                Ok(true)
            })
            .await
    }
    pub fn raw_original_balance(&self) -> crate::NumberInput {
        match self.raw_original("balance") {
            Some(crate::records::AttributeValue::Text(value)) => value.into(),
            Some(crate::records::AttributeValue::Integer(value)) => value.into(),
            _ => 0.into(),
        }
    }
    pub async fn wallet(self: &std::sync::Arc<Self>) -> Result<std::sync::Arc<Self>, crate::Error> {
        Ok(self.clone())
    }
    pub fn uuid(&self) -> String {
        text_attribute(self._record.state().attribute("uuid"))
    }
    /// An unsaved default wallet can have no persisted primary key.
    pub fn key(&self) -> Option<crate::state::WalletKey> {
        self._record.state().key()
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TransactionType {
    Deposit,
    Withdraw,
}

/// Typed query over actual configured transaction records.
#[derive(Default, Clone)]
pub struct TransactionQuery {
    pub(crate) wallet_id: Option<Option<crate::state::WalletKey>>,
    pub(crate) payable: Option<(String, Option<crate::state::WalletKey>)>,
    pub(crate) kind: Option<TransactionType>,
    pub(crate) confirmed: Option<bool>,
    pub(crate) latest: bool,
    pub(crate) meta_text: Vec<(String, String)>,
    pub(crate) filters: Vec<TransactionFilter>,
    pub(crate) joins: Vec<(String, String, String)>,
    pub(crate) columns: Option<Vec<String>>,
    pub(crate) eager_wallet: bool,
    pub(crate) parent_connection: Option<String>,
}
#[derive(Clone)]
pub(crate) enum TransactionFilter {
    MetaNull,
    MetaIn(String, Vec<String>),
    CreatedBetween(laravel::time::ZonedDateTime, laravel::time::ZonedDateTime),
    PayableId(crate::state::WalletKey),
    PayableType(String),
    Nested(Box<TransactionQuery>),
}
impl TransactionQuery {
    pub(crate) fn for_wallet(key: Option<crate::state::WalletKey>) -> Self {
        Self {
            wallet_id: Some(key),
            ..Self::default()
        }
    }
    pub(crate) fn for_payable(kind: String, key: Option<crate::state::WalletKey>) -> Self {
        Self {
            payable: Some((kind, key)),
            ..Self::default()
        }
    }

    pub fn latest(mut self) -> Self {
        self.latest = true;
        self
    }
    pub fn where_meta_text(mut self, key: &str, value: &str) -> Self {
        self.meta_text.push((key.to_owned(), value.to_owned()));
        self
    }
    pub async fn first(&self) -> Result<Option<std::sync::Arc<Transaction>>, crate::Error> {
        crate::persistence::first_transaction(self).await
    }
    pub async fn get(&self) -> Result<Vec<std::sync::Arc<Transaction>>, crate::Error> {
        crate::persistence::transactions(self).await
    }
    pub fn where_wallet_id(mut self, key: Option<crate::state::WalletKey>) -> Self {
        self.wallet_id = Some(key);
        self
    }
    pub fn where_type(mut self, kind: TransactionType) -> Self {
        self.kind = Some(kind);
        self
    }
    pub fn where_confirmed(mut self, confirmed: bool) -> Self {
        self.confirmed = Some(confirmed);
        self
    }
    pub async fn count(&self) -> Result<u64, crate::Error> {
        crate::persistence::transaction_count(self).await
    }
    pub async fn update_confirmed(&self, confirmed: bool) -> Result<u64, crate::Error> {
        crate::persistence::transaction_update_confirmed(self, confirmed).await
    }
    pub async fn sum_amount(&self) -> Result<crate::NumberInput, crate::Error> {
        crate::persistence::transaction_sum_amount(self).await
    }
    pub async fn delete(&self) -> Result<u64, crate::Error> {
        crate::persistence::transaction_delete(self).await
    }
}

/// Configurable record/query extension used by operational adapters and source doubles.
#[async_trait::async_trait]
pub trait WalletQueryPort: Send + Sync {
    fn where_key(
        self: std::sync::Arc<Self>,
        key: Option<crate::state::WalletKey>,
    ) -> std::sync::Arc<dyn WalletQueryPort>;
    async fn update(&self, values: crate::Metadata) -> Result<u64, crate::Error>;
}
pub trait WalletQueryProvider {
    fn new_query(&self) -> std::sync::Arc<dyn WalletQueryPort>;
}

/// Polymorphic relation values are real hydrated host models, not class labels.
pub trait PayableModel: ModelOwner + std::any::Any {
    fn as_any(&self) -> &dyn std::any::Any;
}
impl<T: ModelOwner + std::any::Any> PayableModel for T {
    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
}

#[async_trait::async_trait]
pub trait PayableModelResolver: Send + Sync {
    async fn load(
        &self,
        kind: &str,
        key: &crate::state::WalletKey,
    ) -> Result<Option<std::sync::Arc<dyn PayableModel>>, crate::Error>;

    /// Inherit the parent model's named connection when the related native model
    /// has no explicit connection. The task-local scope never changes app globals.
    async fn load_on(
        &self,
        kind: &str,
        key: &crate::state::WalletKey,
        connection: Option<&str>,
    ) -> Result<Option<std::sync::Arc<dyn PayableModel>>, crate::Error> {
        match connection {
            Some(name) => {
                laravel::db::using_connection(name.to_owned(), self.load(kind, key)).await
            }
            None => self.load(kind, key).await,
        }
    }
}

mod resolver;
pub use resolver::PayableModelRegistry;
mod transfer;
pub use transfer::TransferQuery;

/// Actual configured holder-wallet relation query, not a fixture-local wallet list.
#[derive(Default, Clone)]
pub struct WalletRelationQuery {
    pub(crate) parent_connection: Option<String>,
    pub(crate) holder_kind: String,
    pub(crate) holder_key: Option<crate::state::WalletKey>,
    pub(crate) uuids: Vec<Vec<String>>,
    pub(crate) uuid: Vec<String>,
}
impl WalletRelationQuery {
    pub fn where_in_uuids(mut self, uuids: &[String]) -> Self {
        self.uuids.push(uuids.to_vec());
        self
    }
    pub async fn count(&self) -> Result<u64, crate::Error> {
        crate::persistence::named_wallet_count(self).await
    }
    pub fn where_uuid(mut self, uuid: &str) -> Self {
        self.uuid.push(uuid.to_owned());
        self
    }
    pub async fn get(&self) -> Result<Vec<std::sync::Arc<Wallet>>, crate::Error> {
        crate::persistence::named_wallets(self).await
    }
    pub async fn first(&self) -> Result<Option<std::sync::Arc<Wallet>>, crate::Error> {
        crate::persistence::first_named_wallet(self).await
    }
}

/// Source purchase-ledger model, separate from purchase query input DTOs.
#[derive(Default)]
pub struct Purchase {
    configuration: crate::config::WalletPurchaseConfig,
    table: std::sync::Mutex<Option<String>>,
    row: Option<PurchaseAttributes>,
}
impl Purchase {
    /// Retain a live input handle without selecting a table during construction.
    /// Direct `Default` is standalone; app models receive their configured handle.
    pub fn new(configuration: crate::config::WalletPurchaseConfig) -> Self {
        Self {
            configuration,
            table: std::sync::Mutex::new(None),
            row: None,
        }
    }

    pub fn get_table(&self) -> String {
        let mut table = self
            .table
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some(table) = table.as_ref().filter(|table| !table.is_empty()) {
            return table.clone();
        }
        let selected = self
            .configuration
            .configured_table()
            .unwrap_or_else(|| "wallet_purchases".to_owned());
        // Empty names stay eligible for another live config read on the next call.
        *table = Some(selected.clone());
        selected
    }

    /// Source inherited `setTable`: override this instance, or reset with empty/None.
    pub fn set_table(&self, table: Option<String>) -> &Self {
        *self
            .table
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = table;
        self
    }
}

/// Typed source create input retains its actual backed enum rather than its label.
#[derive(Clone)]
pub struct PurchaseAttributes {
    pub transfer_id: Option<crate::state::WalletKey>,
    pub from_id: Option<crate::state::WalletKey>,
    pub to_id: Option<crate::state::WalletKey>,
    pub status: crate::transfer::TransferStatus,
}
pub struct PurchaseModelQuery {
    pub(crate) table: String,
}
impl PurchaseModelQuery {
    pub async fn create(
        &self,
        input: PurchaseAttributes,
    ) -> Result<std::sync::Arc<Purchase>, crate::Error> {
        crate::persistence::purchase::create(&self.table, input).await
    }
    pub async fn first_or_fail(&self) -> Result<std::sync::Arc<Purchase>, crate::Error> {
        crate::persistence::purchase::first(&self.table)
            .await?
            .ok_or_else(|| {
                crate::Error::from_parts(
                    crate::ErrorKind::ModelNotFound,
                    "Purchase record was not found",
                    "0",
                    crate::ErrorOrigin::External,
                    None,
                )
            })
    }
}
impl Purchase {
    pub(crate) fn from_attributes(table: &str, attributes: PurchaseAttributes) -> Self {
        Self {
            configuration: crate::config::WalletPurchaseConfig::default(),
            table: std::sync::Mutex::new(Some(table.into())),
            row: Some(attributes),
        }
    }
    pub fn new_query(&self) -> PurchaseModelQuery {
        PurchaseModelQuery {
            table: self.get_table(),
        }
    }
    pub fn status(&self) -> crate::transfer::TransferStatus {
        self.row
            .as_ref()
            .map_or(crate::transfer::TransferStatus::Transfer, |row| row.status)
    }
    pub async fn transfer(&self) -> Result<Option<std::sync::Arc<Transfer>>, crate::Error> {
        match &self.row {
            Some(row) => crate::persistence::transfer_by_id(row.transfer_id.as_ref()).await,
            None => Ok(None),
        }
    }
    pub async fn from_wallet(&self) -> Result<Option<std::sync::Arc<Wallet>>, crate::Error> {
        match &self.row {
            Some(row) => crate::persistence::find_wallet_by_id(row.from_id.as_ref()).await,
            None => Ok(None),
        }
    }
    pub async fn to_wallet(&self) -> Result<Option<std::sync::Arc<Wallet>>, crate::Error> {
        match &self.row {
            Some(row) => crate::persistence::find_wallet_by_id(row.to_id.as_ref()).await,
            None => Ok(None),
        }
    }
}

impl TransactionQuery {
    pub fn where_meta_null(mut self) -> Self {
        self.filters.push(TransactionFilter::MetaNull);
        self
    }
    pub fn where_meta_text_in(mut self, key: &str, values: &[&str]) -> Self {
        self.filters.push(TransactionFilter::MetaIn(
            key.to_owned(),
            values.iter().map(|value| (*value).to_owned()).collect(),
        ));
        self
    }
    pub fn where_created_between(
        mut self,
        start: laravel::time::ZonedDateTime,
        end: laravel::time::ZonedDateTime,
    ) -> Self {
        self.filters
            .push(TransactionFilter::CreatedBetween(start, end));
        self
    }
    pub fn where_payable_id(mut self, key: crate::state::WalletKey) -> Self {
        self.filters.push(TransactionFilter::PayableId(key));
        self
    }
    pub fn where_payable_type(mut self, kind: &str) -> Self {
        self.filters
            .push(TransactionFilter::PayableType(kind.to_owned()));
        self
    }
    pub fn join(mut self, table: &str, left: &str, right: &str) -> Self {
        self.joins
            .push((table.to_owned(), left.to_owned(), right.to_owned()));
        self
    }
    pub fn select(mut self, columns: &[String]) -> Self {
        self.columns = Some(columns.to_vec());
        self
    }
    pub fn order_created_at_desc(mut self) -> Self {
        self.latest = true;
        self
    }
    /// Source Eloquent callback executes its own query; only WHERE state is merged outward.
    pub async fn where_nested<F>(mut self, callback: F) -> Result<Self, crate::Error>
    where
        F: AsyncFnOnce(TransactionQuery) -> Result<TransactionQuery, crate::Error>,
    {
        let nested = callback(Self::default()).await?;
        self.filters
            .push(TransactionFilter::Nested(Box::new(nested)));
        Ok(self)
    }
    pub async fn paginate(
        &self,
        per_page: u64,
        page: u64,
    ) -> Result<TransactionPage, crate::Error> {
        crate::persistence::paginate_transactions(self, per_page, page).await
    }
}
pub struct TransactionPage {
    pub(crate) items: Vec<std::sync::Arc<Transaction>>,
    pub(crate) more: bool,
}
impl TransactionPage {
    pub fn items(&self) -> &[std::sync::Arc<Transaction>] {
        &self.items
    }
    pub fn has_more_pages(&self) -> bool {
        self.more
    }
}

fn text_attribute(value: Option<crate::records::AttributeValue>) -> String {
    match value {
        Some(crate::records::AttributeValue::Text(value)) => value,
        Some(crate::records::AttributeValue::Integer(value)) => value.to_string(),
        _ => String::new(),
    }
}
fn key_attribute(value: Option<crate::records::AttributeValue>) -> Option<crate::state::WalletKey> {
    match value {
        Some(crate::records::AttributeValue::Text(value)) => {
            Some(crate::state::WalletKey::Text(value))
        }
        Some(crate::records::AttributeValue::Integer(value)) => {
            Some(crate::state::WalletKey::Integer(value))
        }
        _ => None,
    }
}
fn json_attribute(value: Option<crate::records::AttributeValue>) -> Option<crate::Metadata> {
    match value {
        Some(crate::records::AttributeValue::Json(value)) if !value.is_null() => Some(value),
        Some(crate::records::AttributeValue::Text(value)) => crate::json::decode_metadata(&value)
            .ok()
            .filter(|value: &serde_json::Value| !value.is_null()),
        _ => None,
    }
}

#[cfg(test)]
mod owner_tests {
    use super::*;
    use std::sync::{Arc, RwLock};

    #[test]
    fn holder_clones_share_the_first_cached_wallet_and_forget_together() {
        let holder = HolderRef::new("owner", crate::state::WalletKey::Integer(8));
        let cloned = holder.clone();
        assert!(holder.get_cached_wallet().is_none());
        assert_eq!(holder.instance_id(), cloned.instance_id());
        let first = Arc::new(Wallet::default());
        let second = Arc::new(Wallet::default());
        assert!(Arc::ptr_eq(
            &holder.cache_wallet_if_absent(first.clone()),
            &first
        ));
        assert!(Arc::ptr_eq(
            &cloned.cache_wallet_if_absent(second.clone()),
            &first
        ));
        assert!(Arc::ptr_eq(&holder.get_cached_wallet().unwrap(), &first));
        cloned.forget_cached_wallet();
        assert!(holder.get_cached_wallet().is_none());
        assert!(Arc::ptr_eq(
            &holder.cache_wallet_if_absent(second.clone()),
            &second
        ));
    }

    #[test]
    fn equal_database_keys_do_not_share_model_instance_relations() {
        let first = HolderRef::new("owner", crate::state::WalletKey::Integer(8));
        let other = HolderRef::new("owner", crate::state::WalletKey::Integer(8));
        assert_eq!(first, other);
        assert!(!first.same_instance(&other));
        assert_ne!(first.instance_id(), other.instance_id());
        let wallet = Arc::new(Wallet::default());
        first.cache_wallet_if_absent(wallet.clone());
        assert!(other.get_cached_wallet().is_none());
        assert!(Arc::ptr_eq(&first.get_cached_wallet().unwrap(), &wallet));
    }

    #[test]
    fn model_owner_reads_the_wallet_adapter_live_key() {
        struct Owner {
            holder: HolderRef,
            key: RwLock<Option<crate::state::WalletKey>>,
        }
        impl WalletOwner for Owner {
            fn model_object(&self) -> Option<&crate::cast::ModelObject> {
                Some(self)
            }
            fn holder_ref(&self) -> &HolderRef {
                &self.holder
            }
            fn model_key(&self) -> Option<crate::state::WalletKey> {
                self.key.read().unwrap().clone()
            }
        }
        let owner = Owner {
            holder: HolderRef::unsaved("owner"),
            key: RwLock::new(None),
        };
        assert!(ModelOwner::model_key(&owner).is_none());
        *owner.key.write().unwrap() = Some(crate::state::WalletKey::Integer(23));
        assert_eq!(
            ModelOwner::model_key(&owner),
            Some(crate::state::WalletKey::Integer(23))
        );
        assert!(owner.holder.key.is_none());
    }
}

mod confirmation;

mod operations;

mod transaction;

mod holder;

mod wallet_query;
