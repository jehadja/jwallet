//! Explicit raw record transport and configured projection contracts.
//! Shared mutable state preserves caller-supplied values and original snapshots.
use crate::{Error, Metadata, state::WalletKey};
use std::{any::Any, sync::Arc};

/// Raw scalar identity is retained; LegacyFloat is never internal monetary arithmetic.
#[derive(Clone, Debug, PartialEq)]
pub enum AttributeValue {
    Null,
    Bool(bool),
    Integer(i64),
    LegacyFloat(f64),
    Text(String),
    Json(Metadata),
    DateTime(laravel::time::ZonedDateTime),
}
pub type Attributes = Vec<(String, AttributeValue)>;

#[derive(Clone, Debug)]
pub struct RecordSeed {
    /// Source model configured connection name; None differs from an explicit name.
    pub connection: Option<String>,
    /// None means FIRST get_table still has to select and memoize actual config.
    pub table: Option<String>,
    pub key: Option<WalletKey>,
    pub exists: bool,
    pub attributes: Attributes,
    pub original: Attributes,
}
impl RecordSeed {
    /// An explicit empty input carrier, not the source wallet's model defaults.
    pub fn empty() -> Self {
        Self {
            connection: None,
            table: None,
            key: None,
            exists: false,
            attributes: vec![],
            original: vec![],
        }
    }
}

macro_rules! record_state {
    ($name:ident) => {
        pub struct $name {
            _seed: std::sync::RwLock<RecordSeed>,
        }
        impl $name {
            pub fn from_seed(seed: RecordSeed) -> Self {
                Self {
                    _seed: std::sync::RwLock::new(seed),
                }
            }
            pub fn attribute(&self, name: &str) -> Option<AttributeValue> {
                self._seed
                    .read()
                    .expect("record seed lock is not poisoned")
                    .attributes
                    .iter()
                    .find(|(key, _)| key == name)
                    .map(|(_, value)| value.clone())
            }
            pub fn original_attribute(&self, name: &str) -> Option<AttributeValue> {
                self._seed
                    .read()
                    .expect("record seed lock is not poisoned")
                    .original
                    .iter()
                    .find(|(key, _)| key == name)
                    .map(|(_, value)| value.clone())
            }
            pub fn key(&self) -> Option<WalletKey> {
                self._seed
                    .read()
                    .expect("record seed lock is not poisoned")
                    .key
                    .clone()
            }
            pub fn exists(&self) -> bool {
                self._seed
                    .read()
                    .expect("record seed lock is not poisoned")
                    .exists
            }
            pub fn stored_table(&self) -> Option<String> {
                self._seed
                    .read()
                    .expect("record seed lock is not poisoned")
                    .table
                    .clone()
            }
            pub fn configured_connection(&self) -> Option<String> {
                self._seed
                    .read()
                    .expect("record seed lock is not poisoned")
                    .connection
                    .clone()
            }
            pub fn snapshot(&self) -> RecordSeed {
                self._seed
                    .read()
                    .expect("record state lock is not poisoned")
                    .clone()
            }
            pub fn set_attribute(&self, name: &str, value: AttributeValue) {
                let mut seed = self
                    ._seed
                    .write()
                    .expect("record state lock is not poisoned");
                if name == "id" {
                    seed.key = match &value {
                        AttributeValue::Integer(value) => Some(WalletKey::Integer(*value)),
                        AttributeValue::Text(value) => Some(WalletKey::Text(value.clone())),
                        _ => None,
                    };
                }
                put_attribute(&mut seed.attributes, name, value);
            }
            pub fn remove_attribute(&self, name: &str) {
                let mut seed = self
                    ._seed
                    .write()
                    .expect("record state lock is not poisoned");
                seed.attributes.retain(|(key, _)| key != name);
                if name == "id" {
                    seed.key = None;
                }
            }
            pub fn replace_seed(&self, seed: RecordSeed) {
                *self
                    ._seed
                    .write()
                    .expect("record state lock is not poisoned") = seed;
            }
            pub fn mark_persisted(&self, key: WalletKey) {
                let mut seed = self
                    ._seed
                    .write()
                    .expect("record state lock is not poisoned");
                let value = match &key {
                    WalletKey::Integer(value) => AttributeValue::Integer(*value),
                    WalletKey::Text(value) => AttributeValue::Text(value.clone()),
                };
                put_attribute(&mut seed.attributes, "id", value);
                seed.key = Some(key);
                seed.exists = true;
                seed.original = seed.attributes.clone();
            }
            pub fn sync_original(&self) {
                let mut seed = self
                    ._seed
                    .write()
                    .expect("record state lock is not poisoned");
                seed.original = seed.attributes.clone();
            }
            pub fn sync_original_attribute(&self, name: &str) {
                let mut seed = self
                    ._seed
                    .write()
                    .expect("record state lock is not poisoned");
                let current = seed
                    .attributes
                    .iter()
                    .find(|(key, _)| key == name)
                    .map(|(_, value)| value.clone());
                if let Some(value) = current {
                    put_attribute(&mut seed.original, name, value);
                } else {
                    seed.original.retain(|(key, _)| key != name);
                }
            }
        }
    };
}
record_state!(WalletRecordState);
record_state!(TransactionRecordState);
record_state!(TransferRecordState);

fn put_attribute(attributes: &mut Attributes, name: &str, value: AttributeValue) {
    if let Some((_, current)) = attributes.iter_mut().find(|(key, _)| key == name) {
        *current = value;
    } else {
        attributes.push((name.to_owned(), value));
    }
}

impl Default for WalletRecordState {
    fn default() -> Self {
        let attributes = vec![
            ("balance".into(), AttributeValue::Integer(0)),
            ("decimal_places".into(), AttributeValue::Integer(2)),
        ];
        Self::from_seed(RecordSeed {
            original: attributes.clone(),
            attributes,
            ..RecordSeed::empty()
        })
    }
}
impl Default for TransactionRecordState {
    fn default() -> Self {
        Self::from_seed(RecordSeed::empty())
    }
}
impl Default for TransferRecordState {
    fn default() -> Self {
        Self::from_seed(RecordSeed::empty())
    }
}

/// Lightweight model-prototype routing for unscoped class queries. A custom
/// factory can override this without constructing a record or running its hooks.
/// Instance writes additionally honor the route retained by their actual record.
/// Identity declared by a configured record factory, without constructing a record.
#[derive(Clone, Debug)]
pub struct ModelIdentity {
    type_id: std::any::TypeId,
    rust_name: &'static str,
    morph_alias: Option<String>,
}
impl ModelIdentity {
    pub fn of<T: std::any::Any + ?Sized>() -> Self {
        Self {
            type_id: std::any::TypeId::of::<T>(),
            rust_name: std::any::type_name::<T>(),
            morph_alias: None,
        }
    }
    pub fn with_morph_alias(mut self, alias: impl Into<String>) -> Self {
        self.morph_alias = Some(alias.into());
        self
    }
    pub fn type_id(&self) -> std::any::TypeId {
        self.type_id
    }
    pub fn rust_name(&self) -> &'static str {
        self.rust_name
    }
    pub fn morph_alias(&self) -> Option<&str> {
        self.morph_alias.as_deref()
    }
    pub fn morph_name(&self) -> &str {
        self.morph_alias().unwrap_or(self.rust_name)
    }
}
#[derive(Clone, Debug, Default)]
pub struct RecordRoute {
    pub model_identity: Option<ModelIdentity>,
    pub table: Option<String>,
    pub connection: Option<String>,
}

impl RecordRoute {
    pub fn with_model_identity(mut self, identity: ModelIdentity) -> Self {
        self.model_identity = Some(identity);
        self
    }
}
macro_rules! record_contract {
    ($record:ident, $factory:ident, $state:ident) => {
        pub trait $record: Any + Send + Sync {
            fn model_identity(&self) -> ModelIdentity {
                ModelIdentity::of::<Self>()
            }
            fn state(&self) -> &Arc<$state>;
            fn as_any(&self) -> &dyn Any;
        }
        pub trait $factory: Send + Sync {
            fn route(&self) -> RecordRoute {
                RecordRoute::default()
            }
            fn make(&self, state: Arc<$state>) -> Result<Arc<dyn $record>, Error>;
        }
    };
}
pub trait WalletRecord: Any + Send + Sync {
    /// Declared native record type; default dispatch uses the concrete implementor.
    fn model_identity(&self) -> ModelIdentity {
        ModelIdentity::of::<Self>()
    }
    fn state(&self) -> &Arc<WalletRecordState>;
    fn as_any(&self) -> &dyn Any;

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
}
pub trait WalletRecordFactory: Send + Sync {
    fn route(&self) -> RecordRoute {
        RecordRoute::default()
    }
    fn make(&self, state: Arc<WalletRecordState>) -> Result<Arc<dyn WalletRecord>, Error>;
}

record_contract!(
    TransactionRecord,
    TransactionRecordFactory,
    TransactionRecordState
);
record_contract!(TransferRecord, TransferRecordFactory, TransferRecordState);

macro_rules! base_record {
    ($record:ident, $factory:ident, $state:ident, $contract:ident, $factory_contract:ident) => {
        pub struct $record {
            state: Arc<$state>,
        }
        impl $record {
            pub fn from_state(state: Arc<$state>) -> Self {
                Self { state }
            }
        }
        impl Default for $record {
            fn default() -> Self {
                Self::from_state(Arc::new($state::default()))
            }
        }
        impl $contract for $record {
            fn state(&self) -> &Arc<$state> {
                &self.state
            }
            fn as_any(&self) -> &dyn Any {
                self
            }
        }
        pub struct $factory;
        impl $factory_contract for $factory {
            fn route(&self) -> RecordRoute {
                RecordRoute::default().with_model_identity(ModelIdentity::of::<$record>())
            }
            fn make(&self, state: Arc<$state>) -> Result<Arc<dyn $contract>, Error> {
                Ok(Arc::new($record::from_state(state)))
            }
        }
    };
}
base_record!(
    BaseWalletRecord,
    BaseWalletRecordFactory,
    WalletRecordState,
    WalletRecord,
    WalletRecordFactory
);
base_record!(
    BaseTransactionRecord,
    BaseTransactionRecordFactory,
    TransactionRecordState,
    TransactionRecord,
    TransactionRecordFactory
);
base_record!(
    BaseTransferRecord,
    BaseTransferRecordFactory,
    TransferRecordState,
    TransferRecord,
    TransferRecordFactory
);

/// Relations select from these bindings; base model IoC factories remain separate.
pub struct ConfiguredRecordFactories {
    _wallet: std::sync::RwLock<Arc<dyn WalletRecordFactory>>,
    _transaction: std::sync::RwLock<Arc<dyn TransactionRecordFactory>>,
    _transfer: std::sync::RwLock<Arc<dyn TransferRecordFactory>>,
}
impl ConfiguredRecordFactories {
    pub fn new(
        wallet: Arc<dyn WalletRecordFactory>,
        transaction: Arc<dyn TransactionRecordFactory>,
        transfer: Arc<dyn TransferRecordFactory>,
    ) -> Self {
        Self {
            _wallet: std::sync::RwLock::new(wallet),
            _transaction: std::sync::RwLock::new(transaction),
            _transfer: std::sync::RwLock::new(transfer),
        }
    }
    pub fn wallet_factory(&self) -> Arc<dyn WalletRecordFactory> {
        self._wallet
            .read()
            .expect("relation factory lock is not poisoned")
            .clone()
    }
    pub fn transaction_factory(&self) -> Arc<dyn TransactionRecordFactory> {
        self._transaction
            .read()
            .expect("relation factory lock is not poisoned")
            .clone()
    }
    pub fn transfer_factory(&self) -> Arc<dyn TransferRecordFactory> {
        self._transfer
            .read()
            .expect("relation factory lock is not poisoned")
            .clone()
    }
    pub fn set_wallet_factory(&self, factory: Arc<dyn WalletRecordFactory>) {
        *self
            ._wallet
            .write()
            .expect("relation factory lock is not poisoned") = factory
    }
    pub fn set_transaction_factory(&self, factory: Arc<dyn TransactionRecordFactory>) {
        *self
            ._transaction
            .write()
            .expect("relation factory lock is not poisoned") = factory
    }
    pub fn set_transfer_factory(&self, factory: Arc<dyn TransferRecordFactory>) {
        *self
            ._transfer
            .write()
            .expect("relation factory lock is not poisoned") = factory
    }
}

/// Per-application mass-assignment policy used by configured record factories.
#[derive(Default)]
pub struct AttributeAssignmentPolicy {
    _prevent_silent_discard: std::sync::atomic::AtomicBool,
}
impl AttributeAssignmentPolicy {
    pub fn set_prevent_silent_discard(&self, prevent: bool) {
        self._prevent_silent_discard
            .store(prevent, std::sync::atomic::Ordering::Release);
    }
    pub fn prevent_silent_discard(&self) -> bool {
        self._prevent_silent_discard
            .load(std::sync::atomic::Ordering::Acquire)
    }
}
/// Force bypasses the fillable guard, while still requiring source mutator/cast semantics.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AssignmentMode {
    Mass,
    Force,
}

impl TransactionRecordState {
    /// Source model cast/accessor boundary, independent from raw attribute transport.
    pub fn amount(&self) -> String {
        match self.attribute("amount") {
            Some(AttributeValue::Text(value)) => value,
            Some(AttributeValue::Integer(value)) => value.to_string(),
            _ => String::new(),
        }
    }
    pub fn meta(&self) -> Option<Metadata> {
        match self.attribute("meta") {
            Some(AttributeValue::Json(value)) if !value.is_null() => Some(value),
            Some(AttributeValue::Text(value)) => crate::json::decode_metadata(&value)
                .ok()
                .filter(|value| !value.is_null()),
            _ => None,
        }
    }
}

#[cfg(test)]
mod state_tests {
    use super::*;
    use crate::models::{Transaction, TransactionType, Wallet};

    #[test]
    fn attributes_mutate_without_replacing_originals_or_shared_state() {
        let state = Arc::new(TransactionRecordState::from_seed(RecordSeed {
            attributes: vec![("amount".into(), AttributeValue::Text("0005.00".into()))],
            original: vec![("amount".into(), AttributeValue::Integer(5))],
            ..RecordSeed::empty()
        }));
        let record = BaseTransactionRecordFactory.make(state.clone()).unwrap();
        let transaction = Transaction::from_record(record);
        state.set_attribute(
            "amount",
            AttributeValue::Text("-100000000000000000001".into()),
        );
        state.set_attribute(
            "meta",
            AttributeValue::Json(serde_json::json!({"note":"actual"})),
        );
        assert_eq!(transaction.amount(), "-100000000000000000001");
        assert_eq!(
            transaction.meta(),
            Some(serde_json::json!({"note":"actual"}))
        );
        assert!(matches!(
            state.original_attribute("amount"),
            Some(AttributeValue::Integer(5))
        ));
        assert!(Arc::ptr_eq(transaction.record_state().unwrap(), &state));
        state.remove_attribute("meta");
        assert!(transaction.meta().is_none());
    }

    #[test]
    fn persisted_identity_and_originals_update_only_at_explicit_boundaries() {
        let state = WalletRecordState::default();
        state.set_attribute("uuid", AttributeValue::Text("actual-uuid".into()));
        state.mark_persisted(WalletKey::Integer(19));
        assert!(state.exists());
        assert_eq!(state.key(), Some(WalletKey::Integer(19)));
        assert!(
            matches!(state.original_attribute("uuid"), Some(AttributeValue::Text(value)) if value=="actual-uuid")
        );
        state.set_attribute("balance", AttributeValue::Text("37".into()));
        assert!(matches!(
            state.original_attribute("balance"),
            Some(AttributeValue::Integer(0))
        ));
        state.sync_original();
        assert!(
            matches!(state.original_attribute("balance"), Some(AttributeValue::Text(value)) if value=="37")
        );
        state.set_attribute("balance", AttributeValue::Text("41".into()));
        state.set_attribute("uuid", AttributeValue::Text("dirty-uuid".into()));
        state.sync_original_attribute("balance");
        assert!(
            matches!(state.original_attribute("balance"), Some(AttributeValue::Text(value)) if value=="41")
        );
        assert!(
            matches!(state.original_attribute("uuid"), Some(AttributeValue::Text(value)) if value=="actual-uuid")
        );
        assert!(
            matches!(state.attribute("uuid"), Some(AttributeValue::Text(value)) if value=="dirty-uuid")
        );
        state.remove_attribute("uuid");
        state.sync_original_attribute("uuid");
        assert!(state.original_attribute("uuid").is_none());
        assert!(
            matches!(state.original_attribute("balance"), Some(AttributeValue::Text(value)) if value=="41")
        );
    }

    #[test]
    fn snapshots_restore_same_backing_state_and_are_independent_values() {
        let state = Arc::new(WalletRecordState::default());
        let wallet = Wallet::from_record(BaseWalletRecordFactory.make(state.clone()).unwrap());
        let original = state.snapshot();
        state.set_attribute("balance", AttributeValue::Text("81".into()));
        state.mark_persisted(WalletKey::Integer(4));
        assert!(
            matches!(state.attribute("balance"), Some(AttributeValue::Text(value)) if value=="81")
        );
        state.replace_seed(original);
        assert!(!wallet.exists());
        assert!(wallet.key().is_none());
        assert!(matches!(
            state.attribute("balance"),
            Some(AttributeValue::Integer(0))
        ));
        assert!(Arc::ptr_eq(wallet.record_state().unwrap(), &state));
        let mut detached = state.snapshot();
        detached.attributes.clear();
        assert!(state.attribute("balance").is_some());
    }

    #[test]
    fn transaction_readers_keep_exact_amount_and_typed_fields() {
        let state = Arc::new(TransactionRecordState::from_seed(RecordSeed {
            key: Some(WalletKey::Integer(12)),
            exists: true,
            attributes: vec![
                ("wallet_id".into(), AttributeValue::Integer(7)),
                (
                    "payable_id".into(),
                    AttributeValue::Text("owner-key".into()),
                ),
                (
                    "amount".into(),
                    AttributeValue::Text("000123456789012345678901234567890.50".into()),
                ),
                ("type".into(), AttributeValue::Text("withdraw".into())),
                ("confirmed".into(), AttributeValue::Bool(true)),
                (
                    "uuid".into(),
                    AttributeValue::Text("transaction-uuid".into()),
                ),
                (
                    "meta".into(),
                    AttributeValue::Json(serde_json::json!({"hello":"world"})),
                ),
            ],
            ..RecordSeed::empty()
        }));
        let transaction =
            Transaction::from_record(BaseTransactionRecordFactory.make(state).unwrap());
        assert_eq!(transaction.amount(), "000123456789012345678901234567890.50");
        assert_eq!(transaction.key(), Some(WalletKey::Integer(12)));
        assert_eq!(transaction.wallet_key(), Some(WalletKey::Integer(7)));
        assert_eq!(
            transaction.payable_key(),
            Some(WalletKey::Text("owner-key".into()))
        );
        assert!(transaction.confirmed());
        assert_eq!(transaction.transaction_type(), TransactionType::Withdraw);
        assert_eq!(transaction.uuid(), "transaction-uuid");
        transaction
            .set_transaction_type(TransactionType::Deposit)
            .unwrap();
        transaction.set_meta(None).unwrap();
        assert_eq!(transaction.transaction_type(), TransactionType::Deposit);
        assert!(transaction.meta().is_none());
    }

    #[test]
    fn wallet_fields_are_live_and_defaults_belong_to_the_model_only() {
        let wallet = Wallet::default();
        assert_eq!(wallet.decimal_places(), 2);
        assert!(!wallet.exists());
        assert!(wallet.key().is_none());
        assert!(wallet.meta().is_none());
        wallet.set_uuid("wallet-uuid".into()).unwrap();
        wallet.set_decimal_places(5).unwrap();
        wallet
            .set_meta(Some(
                serde_json::json!({"credit":"99999999999999999999", "currency":"EUR"}),
            ))
            .unwrap();
        assert_eq!(wallet.uuid(), "wallet-uuid");
        assert_eq!(wallet.decimal_places(), 5);
        assert_eq!(wallet.credit(), "99999999999999999999");
        assert_eq!(wallet.currency(), "EUR");
        wallet
            .record_state()
            .unwrap()
            .set_attribute("holder_id", AttributeValue::Integer(8));
        wallet
            .record_state()
            .unwrap()
            .set_attribute("holder_type", AttributeValue::Text("actual-holder".into()));
        assert_eq!(wallet.holder_key(), Some(WalletKey::Integer(8)));
        assert_eq!(wallet.holder_type(), "actual-holder");
    }
}
