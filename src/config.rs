//! Package configuration inputs and the process-wide migration-registration flag.
use std::sync::atomic::{AtomicBool, Ordering};

#[derive(Clone, Debug)]
pub struct WalletTables {
    pub prefix: String,
    pub wallet: String,
    pub transaction: String,
    pub transfer: String,
    pub purchase: String,
}
impl Default for WalletTables {
    fn default() -> Self {
        Self {
            prefix: String::new(),
            wallet: "wallets".into(),
            transaction: "transactions".into(),
            transfer: "transfers".into(),
            purchase: "wallet_purchases".into(),
        }
    }
}
impl WalletTables {
    pub fn physical(&self, table: &str) -> String {
        format!("{}{table}", self.prefix)
    }
}

#[derive(Clone, Debug)]
pub struct WalletDefaults {
    pub name: String,
    pub slug: String,
    pub meta: crate::Metadata,
    pub decimal_places: i64,
}
impl Default for WalletDefaults {
    fn default() -> Self {
        Self {
            name: "Default Wallet".into(),
            slug: "default".into(),
            meta: serde_json::json!([]),
            decimal_places: 2,
        }
    }
}

static RUNS_MIGRATIONS: AtomicBool = AtomicBool::new(true);
pub(crate) fn migrations_enabled() -> bool {
    RUNS_MIGRATIONS.load(Ordering::SeqCst)
}
#[derive(Default)]
pub struct WalletConfigure {
    purchase_configuration: WalletPurchaseConfig,
    creating_configuration: WalletCreatingConfig,
}
impl WalletConfigure {
    pub fn purchase_table(&self) -> Result<String, crate::Error> {
        Ok(self
            .purchase_configuration
            .configured_table()
            .unwrap_or_else(|| "wallet_purchases".into()))
    }
    pub fn new_with_purchase_configuration(purchase_configuration: WalletPurchaseConfig) -> Self {
        Self {
            purchase_configuration,
            creating_configuration: WalletCreatingConfig::default(),
        }
    }
    pub fn with_creating_configuration(mut self, configuration: WalletCreatingConfig) -> Self {
        self.creating_configuration = configuration;
        self
    }
    pub fn default_wallet_slug(&self) -> Result<String, crate::Error> {
        Ok(laravel::config().section::<WalletDefaults>().slug.clone())
    }
    pub fn set_creating_decimal_places(&self, _decimal_places: i64) -> Result<(), crate::Error> {
        self.creating_configuration
            .set_decimal_places(_decimal_places);
        Ok(())
    }
    pub fn new() -> Self {
        Self::default()
    }
    pub fn is_runs_migrations(&self) -> bool {
        migrations_enabled()
    }
    pub fn ignore_migrations(&self) {
        RUNS_MIGRATIONS.store(false, Ordering::SeqCst);
    }
    pub fn reset(&self) {
        RUNS_MIGRATIONS.store(true, Ordering::SeqCst);
    }
}

/// Immutable per-application counterpart of source `wallet.math.scale`.
/// Host providers may replace this input before resolving the numeric interface.
/// Live post-boot configuration mutation is not represented by this carrier.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct WalletMathConfig {
    pub scale: i64,
}
impl Default for WalletMathConfig {
    fn default() -> Self {
        Self { scale: 64 }
    }
}

/// Input read when the lazy connection-service factory first constructs its handle.
/// Named/falsy default-host resolution is a separate compatibility TDD boundary.
#[derive(Clone, Debug, Default)]
pub struct WalletDatabaseConfig {
    pub connection: Option<String>,
}

/// Shared, per-application input for the source purchase table configuration.
/// `None` is an absent key; empty and `"0"` remain present strings. Explicit
/// nonstring/null PHP values and environment ingestion remain separate gaps.
#[derive(Clone)]
pub struct WalletPurchaseConfig {
    table: std::sync::Arc<std::sync::Mutex<Option<String>>>,
}

impl Default for WalletPurchaseConfig {
    fn default() -> Self {
        // The published package config has a present literal default.
        Self::new(Some("wallet_purchases".to_owned()))
    }
}

impl WalletPurchaseConfig {
    pub fn new(table: Option<String>) -> Self {
        Self {
            table: std::sync::Arc::new(std::sync::Mutex::new(table)),
        }
    }

    pub fn configured_table(&self) -> Option<String> {
        self.table
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
    }

    pub fn set_table(&self, table: Option<String>) {
        // Only owned strings are accessed under this lock; no user callbacks.
        *self
            .table
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = table;
    }
}

/// Shared per-application overrides used when a wallet is first materialized.
#[derive(Clone, Default)]
pub struct WalletCreatingConfig {
    attributes: std::sync::Arc<std::sync::RwLock<crate::records::Attributes>>,
}
impl WalletCreatingConfig {
    pub fn attributes(&self) -> crate::records::Attributes {
        self.attributes
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
    }
    /// Replace the typed defaults used for subsequently materialized wallets.
    pub fn set_attributes(&self, attributes: crate::records::Attributes) {
        *self
            .attributes
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = attributes;
    }
    pub fn decimal_places(&self) -> Option<i64> {
        self.attributes()
            .into_iter()
            .rev()
            .find_map(|(name, value)| match (name.as_str(), value) {
                ("decimal_places", crate::records::AttributeValue::Integer(value)) => Some(value),
                _ => None,
            })
    }
    pub fn set_decimal_places(&self, value: i64) {
        let mut attributes = self
            .attributes
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        attributes.retain(|(name, _)| name != "decimal_places");
        attributes.push((
            "decimal_places".into(),
            crate::records::AttributeValue::Integer(value),
        ));
    }
}

/// Balance-cache input. `memory` is the native equivalent of the source array store.
#[derive(Clone, Debug)]
pub struct WalletStorageConfig {
    pub store: String,
    /// `None` selects the configured store's forever operation; `Some(Duration::ZERO)` deletes.
    /// The default is one day. Signed nonpositive external TTL values map to zero at their boundary.
    pub ttl: Option<std::time::Duration>,
}
impl Default for WalletStorageConfig {
    fn default() -> Self {
        Self {
            store: "memory".into(),
            ttl: Some(std::time::Duration::from_secs(86_400)),
        }
    }
}
/// Store and lease duration for the framework's owner-checked wallet locks.
#[derive(Clone, Debug)]
pub struct WalletLockConfig {
    pub store: String,
    pub ttl: std::time::Duration,
}
impl Default for WalletLockConfig {
    fn default() -> Self {
        Self {
            store: "memory".into(),
            ttl: std::time::Duration::from_secs(1),
        }
    }
}
