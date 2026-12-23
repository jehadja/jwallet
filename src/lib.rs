//! Exact wallet accounting and Laravel Rust integration.
//!
//! The complete pinned PHP test port was reviewed before implementation began.
//! Native execution and cross-runtime/backend acceptance are tracked separately
//! in the repository work plan.
//!
//! Monetary strings retain their exact value beyond native integer ranges:
//!
//! ```
//! use jwallet::math::MathService;
//! let math = MathService::new(64);
//! assert_eq!(
//!     math.add("1000000000000000000000000", "1", Some(0))?,
//!     "1000000000000000000000001",
//! );
//! # Ok::<(), jwallet::Error>(())
//! ```
//!
//! Register [`JwalletServiceProvider`] in a Laravel application, apply its
//! migrations, and adapt saved host models using [`models::WalletOwner`].
//! Operations run inside the host application's context:
//!
//! ```no_run
//! use jwallet::{Error, models::{Transfer, WalletOwner, WalletTarget}, wallet::WalletService};
//! use std::sync::Arc;
//!
//! async fn fund_and_transfer(
//!     service: &WalletService,
//!     sender: &dyn WalletOwner,
//!     recipient: &dyn WalletOwner,
//! ) -> Result<Arc<Transfer>, Error> {
//!     service.deposit(sender, "10000", None, true).await?;
//!     service.transfer(
//!         WalletTarget::Holder(sender),
//!         WalletTarget::Holder(recipient),
//!         "2500",
//!         None,
//!     ).await
//! }
//! ```

pub mod api;
pub mod atomic;
pub mod basket;
pub mod bookkeeper;
pub mod cart;
pub mod cast;
pub mod clock;
pub mod config;
pub mod database;
pub mod events;
pub mod exchange;
pub mod formatter;
pub mod gift;
pub mod identifier;
pub mod json;
pub mod lock;
pub mod math;
pub mod models;
pub mod payment;
pub mod persistence;
pub mod preparation;
pub mod pricing;
pub mod product;
mod provider;
pub mod purchase;
pub mod records;
pub mod regulator;
pub mod repository;
pub mod state;
pub mod storage;
pub mod transfer;
pub mod transform;
pub mod translation;
pub mod wallet;

/// JSON metadata at the persistence boundary; retain object insertion order.
pub type Metadata = serde_json::Value;

pub use provider::{
    DeferredServiceProvider, JwalletServiceProvider, ServiceDescriptor, ServiceLifetime,
};

laravel::db::migrations!(pub fn migrations = "database/migrations");

mod schema;

/// Create package tables on a fresh connection, without a surrounding test transaction.
/// Applications normally apply the migrations registered by the package provider.
pub async fn create_tables() -> laravel::Result<()> {
    laravel::db::default_connection()?
        .transaction(async |tx| {
            schema::wallets(tx).await?;
            schema::transactions(tx).await?;
            schema::transfers(tx).await?;
            schema::purchases(tx).await?;
            schema::transfer_history_index(tx).await
        })
        .await
}

/// Input identity is retained until the operation under test performs conversion.
#[derive(Clone, Debug, PartialEq)]
pub enum NumberInput {
    Integer(i64),
    LegacyFloat(f64),
    Text(String),
}

/// The source minor-unit operations accept only PHP integer or string inputs.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum MinorAmount {
    Integer(i64),
    Text(String),
}
impl From<i32> for MinorAmount {
    fn from(value: i32) -> Self {
        Self::Integer(i64::from(value))
    }
}
impl From<i64> for MinorAmount {
    fn from(value: i64) -> Self {
        Self::Integer(value)
    }
}
impl From<&str> for MinorAmount {
    fn from(value: &str) -> Self {
        Self::Text(value.to_owned())
    }
}
impl From<String> for MinorAmount {
    fn from(value: String) -> Self {
        Self::Text(value)
    }
}

impl From<i32> for NumberInput {
    fn from(value: i32) -> Self {
        Self::Integer(i64::from(value))
    }
}
impl From<i64> for NumberInput {
    fn from(value: i64) -> Self {
        Self::Integer(value)
    }
}
impl From<f64> for NumberInput {
    fn from(value: f64) -> Self {
        Self::LegacyFloat(value)
    }
}
impl From<&str> for NumberInput {
    fn from(value: &str) -> Self {
        Self::Text(value.to_owned())
    }
}
impl From<String> for NumberInput {
    fn from(value: String) -> Self {
        Self::Text(value)
    }
}

/// Stable error identities for wallet operations and their native boundaries.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ErrorKind {
    NumberFormat,
    RoundingNecessary,
    /// External Brick Math invalid argument, distinct from package argument errors.
    NumericInvalidArgument,
    /// External Brick Math native integer overflow, distinct from coefficient size.
    IntegerOverflow,
    /// External Brick Math true zero-divisor error, not rational syntax failure.
    DivisionByZero,
    /// Source global PHP TypeError, carried with External origin.
    Type,
    /// An item quantity cannot be expanded into a collection of products.
    InvalidQuantity,
    StateNotFound,
    Runtime,
    Exception,
    TransactionFailed,
    /// A movement would span independent SQL transactions.
    ConnectionMismatch,
    /// A durable operation key is already bound to a different or retired request.
    OperationConflict,
    RecordNotFound,
    /// Missing records from a native query, distinct from package repository errors.
    RecordsNotFound,
    ModelNotFound,
    ModelNotRegistered,
    Query,
    CartEmpty,
    ProductEnded,
    AmountInvalid,
    BalanceIsEmpty,
    InsufficientFunds,
    Pdo,
    ConfirmedInvalid,
    UnconfirmedInvalid,
    WalletOwnerInvalid,
    PackageExtension(&'static str),
    External,
}

/// PHP ExceptionInterface membership is distinct from the Rust error carrier.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ErrorOrigin {
    Package,
    External,
    Infrastructure,
}

/// Application package exceptions retain their actual concrete type and identity.
pub trait PackageException: std::error::Error + Send + Sync + 'static {
    fn code(&self) -> &str;
    fn identity(&self) -> &'static str;
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MissingRecords {
    pub keys: Vec<String>,
}

/// A typed failure; the complete wallet error mapping follows the source suite.
#[derive(Clone, Debug)]
pub struct Error {
    identity: std::sync::Arc<()>,
    kind: ErrorKind,
    message: String,
    code: String,
    previous: Option<Box<Error>>,
    origin: ErrorOrigin,
    actual: Option<std::sync::Arc<dyn std::error::Error + Send + Sync>>,
    missing_records: Option<Box<MissingRecords>>,
    commit_acknowledged: bool,
}

#[derive(Debug)]
struct NativeFailure(laravel::Error);
impl std::fmt::Display for NativeFailure {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        std::fmt::Display::fmt(&self.0, formatter)
    }
}
impl std::error::Error for NativeFailure {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        self.0.chain().next()
    }
}

impl Error {
    pub fn missing_records(keys: Vec<String>) -> Self {
        let mut error = Self::from_parts(
            ErrorKind::RecordNotFound,
            "The repository did not find the object",
            "512",
            ErrorOrigin::Package,
            None,
        );
        error.missing_records = Some(Box::new(MissingRecords { keys }));
        error
    }
    pub fn missing_keys(&self) -> Option<&[String]> {
        self.missing_records
            .as_ref()
            .map(|missing| missing.keys.as_slice())
    }
    /// Store explicit typed error input; no classification or wrapping policy is applied.
    pub fn from_parts(
        kind: ErrorKind,
        message: impl Into<String>,
        code: impl Into<String>,
        origin: ErrorOrigin,
        previous: Option<Error>,
    ) -> Self {
        Self {
            identity: std::sync::Arc::new(()),
            kind,
            message: message.into(),
            code: code.into(),
            previous: previous.map(Box::new),
            origin,
            actual: None,
            missing_records: None,
            commit_acknowledged: false,
        }
    }
    /// Convert a domain error for a native framework callback without losing its
    /// typed identity when that framework boxes an after-commit failure.
    pub fn into_framework(self) -> laravel::Error {
        crate::events::DispatchFailure(self).into()
    }

    /// Preserve the first logical crate error through native framework transport only.
    pub fn from_framework_transport(actual: laravel::Error) -> Self {
        if let Some(logical) = actual.downcast_ref::<Self>() {
            logical.clone()
        } else if let Some(carrier) = actual.downcast_ref::<crate::events::DispatchFailure>() {
            carrier.0.clone()
        } else if let Some(committed) = actual.downcast_ref::<laravel::db::AfterCommitError>() {
            // The SDK wraps listener failures after SQL has committed. Recover only
            // this known transport wrapper, preserving the logical outer exception.
            let mut source = std::error::Error::source(committed);
            while let Some(error) = source {
                if let Some(logical) = error.downcast_ref::<Self>() {
                    return logical.clone().after_sql_commit();
                }
                source = error.source();
            }
            Self::infrastructure(actual).after_sql_commit()
        } else {
            Self::infrastructure(actual)
        }
    }
    /// Construct a new exception of the same outer category with the supplied cause.
    pub fn with_previous(mut self, previous: Error) -> Self {
        self.identity = std::sync::Arc::new(());
        self.previous = Some(Box::new(previous));
        self
    }
    /// Retain an actual native transport failure without reclassifying its causes.
    pub fn infrastructure(actual: laravel::Error) -> Self {
        let message = actual.to_string();
        let kind = if actual.is::<laravel::db::RecordNotFound>()
            || actual.is::<laravel::model::ModelNotFound>()
        {
            ErrorKind::RecordsNotFound
        } else {
            ErrorKind::External
        };
        Self {
            identity: std::sync::Arc::new(()),
            kind,
            message,
            code: "0".to_owned(),
            previous: None,
            origin: ErrorOrigin::External,
            actual: Some(std::sync::Arc::new(NativeFailure(actual))),
            missing_records: None,
            commit_acknowledged: false,
        }
    }
    pub fn exception(message: impl Into<String>) -> Self {
        Self {
            identity: std::sync::Arc::new(()),
            kind: ErrorKind::Exception,
            message: message.into(),
            code: "0".to_owned(),
            previous: None,
            origin: ErrorOrigin::External,
            actual: None,
            missing_records: None,
            commit_acknowledged: false,
        }
    }
    pub fn runtime(message: impl Into<String>) -> Self {
        Self {
            identity: std::sync::Arc::new(()),
            kind: ErrorKind::Runtime,
            message: message.into(),
            code: "0".to_owned(),
            previous: None,
            origin: ErrorOrigin::External,
            actual: None,
            missing_records: None,
            commit_acknowledged: false,
        }
    }
    /// Database failure identity at the source PDO exception boundary.
    pub fn pdo(message: impl Into<String>) -> Self {
        Self {
            identity: std::sync::Arc::new(()),
            kind: ErrorKind::Pdo,
            message: message.into(),
            code: "0".to_owned(),
            previous: None,
            origin: ErrorOrigin::External,
            actual: None,
            missing_records: None,
            commit_acknowledged: false,
        }
    }
    pub fn from_package<E: PackageException>(actual: E) -> Self {
        Self {
            identity: std::sync::Arc::new(()),
            kind: ErrorKind::PackageExtension(actual.identity()),
            message: actual.to_string(),
            code: actual.code().to_owned(),
            previous: None,
            origin: ErrorOrigin::Package,
            actual: Some(std::sync::Arc::new(actual)),
            missing_records: None,
            commit_acknowledged: false,
        }
    }
    /// Compare the source exception instance represented by two carriers.
    ///
    /// Cloning the carrier retains that instance. Adding a previous error with
    /// `with_previous` constructs a new instance and leaves existing handles unchanged.
    pub fn same_instance(&self, other: &Self) -> bool {
        std::sync::Arc::ptr_eq(&self.identity, &other.identity)
    }
    pub fn origin(&self) -> ErrorOrigin {
        self.origin
    }
    /// True when the SDK acknowledged the SQL commit before reporting this error.
    /// A false result does not prove rollback or make a retry safe.
    pub fn sql_commit_acknowledged(&self) -> bool {
        std::iter::successors(Some(self), |error| error.previous()).any(|error| {
            error.commit_acknowledged
                || error
                    .native_error::<laravel::db::AfterCommitError>()
                    .is_some()
        })
    }
    // A package error from a listener can describe a durable movement. Only
    // the unacknowledged case is eligible for the upstream safe fallback.
    pub(crate) fn can_suppress(&self) -> bool {
        self.origin() == ErrorOrigin::Package && !self.sql_commit_acknowledged()
    }
    pub(crate) fn after_sql_commit(mut self) -> Self {
        self.commit_acknowledged = true;
        self
    }
    pub(crate) fn connection_mismatch() -> Self {
        Self::from_parts(
            ErrorKind::ConnectionMismatch,
            "Wallet movement requires a single database connection",
            "0",
            ErrorOrigin::External,
            None,
        )
    }
    /// Inspect the retained concrete native error without discarding its identity.
    pub fn native_error<E: std::error::Error + Send + Sync + 'static>(&self) -> Option<&E> {
        let actual = self.actual.as_deref()?;
        actual.downcast_ref::<E>().or_else(|| {
            actual
                .downcast_ref::<NativeFailure>()?
                .0
                .downcast_ref::<E>()
        })
    }
    pub fn package_exception<E: PackageException>(&self) -> Option<&E> {
        self.actual.as_deref()?.downcast_ref::<E>()
    }
    pub fn previous(&self) -> Option<&Error> {
        self.previous.as_deref()
    }
    pub fn kind(&self) -> ErrorKind {
        self.kind
    }
    pub fn message(&self) -> &str {
        &self.message
    }
    pub fn code(&self) -> &str {
        &self.code
    }
}

impl std::fmt::Display for Error {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(&self.message)
    }
}
impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        if let Some(previous) = self.previous() {
            Some(previous)
        } else {
            self.actual
                .as_deref()
                .map(|actual| actual as &(dyn std::error::Error + 'static))
        }
    }
}

/// Lossless widening of the source int|string minor input into math's larger union.
impl From<MinorAmount> for NumberInput {
    fn from(value: MinorAmount) -> Self {
        match value {
            MinorAmount::Integer(value) => Self::Integer(value),
            MinorAmount::Text(value) => Self::Text(value),
        }
    }
}

pub mod balance_state;

pub mod projector;

#[cfg(test)]
mod framework_transport_checks;

pub mod eager;

pub mod assistant;
