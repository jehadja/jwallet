//! Passive financial observations; native original assertions remain authoritative.
use jwallet::{
    Error, ErrorKind,
    events::{BalanceUpdatedEvent, TransactionCreatedEvent, WalletCreatedEvent},
};
use serde_json::{Value, json};
use std::{
    cell::RefCell,
    collections::HashMap,
    fs::OpenOptions,
    io::Write,
    sync::{LazyLock, Mutex},
};

#[derive(Default)]
struct State {
    case: String,
    checkpoints: Vec<Value>,
    errors: Vec<Value>,
    events: Vec<Value>,
    counts: HashMap<String, usize>,
    constructors: Vec<Value>,
    query_diagnostics: Vec<Value>,
}

#[derive(Default)]
struct Recorder {
    state: Option<State>,
    ready: bool,
    component_details: Vec<Value>,
}

// The trace runner starts one exact case in a new process. Its callbacks may
// run on different threads and must share the same recorder. During ordinary
// cargo test, each libtest worker has independent operator probes. Inactive
// wallet cases on other workers must neither append to nor drain a probe.
static EXACT: LazyLock<Option<Mutex<Recorder>>> = LazyLock::new(|| {
    std::env::var_os("JWALLET_FINANCIAL_TRACE").map(|_| Mutex::new(Recorder::default()))
});
thread_local! {
    static LOCAL: RefCell<Recorder> = RefCell::default();
}

fn with_recorder<R>(f: impl FnOnce(&mut Recorder) -> R) -> R {
    match EXACT.as_ref() {
        Some(process) => f(&mut process.lock().expect("exact financial recorder poisoned")),
        None => LOCAL.with_borrow_mut(f),
    }
}
fn recording() -> bool {
    with_recorder(|recorder| recorder.state.is_some())
}
fn observe(f: impl FnOnce(&mut State)) {
    with_recorder(|recorder| {
        if let Some(state) = recorder.state.as_mut() {
            f(state);
        }
    });
}
fn start(case: &str) {
    with_recorder(|recorder| {
        assert!(
            recorder.state.is_none(),
            "financial recorder already active"
        );
        recorder.component_details.clear();
        recorder.state = Some(State {
            case: case.into(),
            ..State::default()
        });
    });
}
fn take() -> State {
    with_recorder(|recorder| recorder.state.take().expect("active financial recorder"))
}

fn event(value: Value) {
    observe(|state| {
        state.events.push(value);
    });
}
pub(crate) fn observe_builder(
    builder: laravel::foundation::ApplicationBuilder,
) -> laravel::foundation::ApplicationBuilder {
    builder.with_events(|events, _| {
        events.listen_at_dispatch(async |event: laravel::event::Event<WalletCreatedEvent>| {
            let holder = match &event.holder_id { jwallet::state::WalletKey::Integer(id) => json!(id), jwallet::state::WalletKey::Text(id) => json!(id) };
            self::event(json!({"kind":"WalletCreated","holder_type":event.holder_type,"holder_id":holder,
                "wallet_id":event.wallet_id,"wallet_uuid":event.wallet_uuid,"created_at":event.created_at.to_string()}));
            Ok::<(), laravel::Error>(())
        });
        events.listen_at_dispatch(async |event: laravel::event::Event<TransactionCreatedEvent>| {
            self::event(json!({"kind":"TransactionCreated","id":event.id,"wallet_id":event.wallet_id,
                "type":match event.transaction_type { jwallet::models::TransactionType::Deposit=>"deposit",jwallet::models::TransactionType::Withdraw=>"withdraw" },
                "created_at":event.created_at.to_string()}));
            Ok::<(), laravel::Error>(())
        });
        events.listen_at_dispatch(async |event: laravel::event::Event<BalanceUpdatedEvent>| {
            self::event(json!({"kind":"BalanceUpdated","wallet_id":event.wallet_id,"wallet_uuid":event.wallet_uuid,
                "balance":event.balance,"updated_at":event.updated_at.to_string()}));
            Ok::<(), laravel::Error>(())
        });
        with_recorder(|recorder| recorder.ready = true);
    })
}

pub fn create_app() -> laravel::Application {
    observe_builder(crate::support::app_builder()).create()
}
pub fn create_extension_app() -> laravel::Application {
    crate::support::extensions::create_extension_app()
}
pub fn create_money_app() -> laravel::Application {
    crate::support::extensions::create_money_app()
}

pub trait Actual {
    fn typed(&self) -> Value;
    fn present(&self) -> bool {
        true
    }
}
macro_rules! integers { ($($kind:ty),*) => { $(impl Actual for $kind { fn typed(&self)->Value { json!({"type":"int","value":self.to_string()}) } })* }; }
integers!(i32, i64, u32, u64, usize, isize);
impl Actual for bool {
    fn typed(&self) -> Value {
        json!({"type":"bool","value":self})
    }
}
impl Actual for f64 {
    fn typed(&self) -> Value {
        assert!(self.is_finite());
        json!({"type":"float64_bits","value":format!("{:016x}",self.to_bits())})
    }
}
impl Actual for str {
    fn typed(&self) -> Value {
        json!({"type":"string","value":self})
    }
}
impl Actual for String {
    fn typed(&self) -> Value {
        self.as_str().typed()
    }
}
impl<T: Actual + ?Sized> Actual for &T {
    fn typed(&self) -> Value {
        (*self).typed()
    }
    fn present(&self) -> bool {
        (*self).present()
    }
}
impl<T> Actual for std::sync::Arc<T> {
    fn typed(&self) -> Value {
        json!({"type":"object","value":{}})
    }
}
impl<T: Actual> Actual for Option<T> {
    fn typed(&self) -> Value {
        self.as_ref()
            .map_or_else(|| json!({"type":"null"}), Actual::typed)
    }
    fn present(&self) -> bool {
        self.is_some()
    }
}
impl Actual for jwallet::state::WalletKey {
    fn typed(&self) -> Value {
        match self {
            Self::Integer(n) => n.typed(),
            Self::Text(s) => s.typed(),
        }
    }
}
impl Actual for Error {
    fn typed(&self) -> Value {
        observed_error(self)
    }
}
impl Actual for jwallet::models::TransactionType {
    fn typed(&self) -> Value {
        let (case, value) = match self {
            Self::Deposit => ("Deposit", "deposit"),
            Self::Withdraw => ("Withdraw", "withdraw"),
        };
        // Explicit native-enum mapping: retain the source enum class/case/backing
        // value, derived only from this actually returned Rust variant.
        json!({"type":"object","value":{
            "class":"Bavix\\Wallet\\Enums\\TransactionType".typed(),
            "case":case.typed(),"value":value.typed()}})
    }
}
impl Actual for ErrorKind {
    fn typed(&self) -> Value {
        json!({"type":"string","value":error_class(*self)})
    }
}
impl Actual for Value {
    fn typed(&self) -> Value {
        match self {
            Value::Null => json!({"type":"null"}),
            Value::Bool(value) => value.typed(),
            Value::String(value) => value.typed(),
            Value::Number(value) => {
                if let Some(value) = value.as_i64() {
                    value.typed()
                } else if let Some(value) = value.as_u64() {
                    value.typed()
                } else {
                    value.as_f64().unwrap().typed()
                }
            }
            Value::Array(items) => {
                json!({"type":"array","value":items.iter().map(Actual::typed).collect::<Vec<_>>()})
            }
            Value::Object(items) => {
                json!({"type":"map","value":items.iter().map(|(key,value)|json!({"key":key.typed(),"value":value.typed()})).collect::<Vec<_>>()})
            }
        }
    }
}

impl Actual for jwallet::MinorAmount {
    fn typed(&self) -> Value {
        match self {
            Self::Integer(value) => value.typed(),
            Self::Text(value) => value.typed(),
        }
    }
}
impl Actual for jwallet::transfer::TransferStatus {
    fn typed(&self) -> Value {
        let case = match self {
            Self::Exchange => "Exchange",
            Self::Transfer => "Transfer",
            Self::Paid => "Paid",
            Self::Refund => "Refund",
            Self::Gift => "Gift",
        };
        json!({"type":"object","value":{
            "class":"Bavix\\Wallet\\Enums\\TransferStatus".typed(),
            "case":case.typed(),"value":self.name().typed()}})
    }
}
impl Actual for dyn jwallet::product::Product + '_ {
    fn typed(&self) -> Value {
        panic!("opaque Product reference is observed only for source nonnull presence")
    }
}

pub trait ObservedClass {
    fn observed_class(&self) -> &'static str;
}
impl ObservedClass for std::sync::Arc<jwallet::models::Transaction> {
    fn observed_class(&self) -> &'static str {
        if self
            .record::<crate::support::extensions::TransactionMoneyRecord>()
            .is_some()
        {
            "Bavix\\Wallet\\Test\\Infra\\PackageModels\\TransactionMoney"
        } else if self
            .record::<crate::support::models::TestTransaction>()
            .is_some()
        {
            "Bavix\\Wallet\\Test\\Infra\\PackageModels\\Transaction"
        } else if self
            .record::<jwallet::records::BaseTransactionRecord>()
            .is_some()
        {
            "Bavix\\Wallet\\Models\\Transaction"
        } else {
            panic!("unmapped actual transaction record projection")
        }
    }
}
impl ObservedClass for std::sync::Arc<jwallet::models::Wallet> {
    fn observed_class(&self) -> &'static str {
        if self
            .record::<crate::support::models::TestWallet>()
            .is_some()
        {
            "Bavix\\Wallet\\Test\\Infra\\PackageModels\\Wallet"
        } else if self
            .record::<jwallet::records::BaseWalletRecord>()
            .is_some()
        {
            "Bavix\\Wallet\\Models\\Wallet"
        } else {
            panic!("unmapped actual wallet record projection")
        }
    }
}
impl ObservedClass for std::sync::Arc<jwallet::models::Transfer> {
    fn observed_class(&self) -> &'static str {
        if self
            .record::<crate::support::models::TestTransfer>()
            .is_some()
        {
            "Bavix\\Wallet\\Test\\Infra\\PackageModels\\Transfer"
        } else if self
            .record::<jwallet::records::BaseTransferRecord>()
            .is_some()
        {
            "Bavix\\Wallet\\Models\\Transfer"
        } else {
            panic!("unmapped actual transfer record projection")
        }
    }
}
impl ObservedClass for dyn std::any::Any {
    fn observed_class(&self) -> &'static str {
        if self.is::<crate::support::buyers::Buyer>() {
            "Bavix\\Wallet\\Test\\Infra\\Models\\Buyer"
        } else if self.is::<crate::support::items::Item>() {
            "Bavix\\Wallet\\Test\\Infra\\Models\\Item"
        } else if self.is::<crate::support::user_confirm::UserConfirm>() {
            "Bavix\\Wallet\\Test\\Infra\\Models\\UserConfirm"
        } else if self.is::<crate::support::item_policies::ItemDiscount>() {
            "Bavix\\Wallet\\Test\\Infra\\Models\\ItemDiscount"
        } else if self.is::<crate::support::item_policies::ItemDiscountTax>() {
            "Bavix\\Wallet\\Test\\Infra\\Models\\ItemDiscountTax"
        } else if self.is::<crate::support::user_multi::UserMulti>() {
            "Bavix\\Wallet\\Test\\Infra\\Models\\UserMulti"
        } else {
            panic!("unmapped actual dynamic class in the source Product.pay profile")
        }
    }
}
impl<T: ObservedClass + ?Sized> ObservedClass for &T {
    fn observed_class(&self) -> &'static str {
        (*self).observed_class()
    }
}
pub fn checkpoint_class_ref<'a, T: ObservedClass + ?Sized>(site: &str, value: &'a T) -> &'a T {
    checkpoint_class(site, value)
}
impl<T: Actual> Actual for Vec<T> {
    fn typed(&self) -> Value {
        json!({"type":"array","value":self.iter().map(Actual::typed).collect::<Vec<_>>()})
    }
}
impl Actual for jwallet::records::AttributeValue {
    fn typed(&self) -> Value {
        match self {
            Self::Null => json!({"type":"null"}),
            Self::Bool(v) => v.typed(),
            Self::Integer(v) => v.typed(),
            Self::Text(v) => v.typed(),
            Self::Json(v) => v.typed(),
            Self::LegacyFloat(v) => v.typed(),
            Self::DateTime(v) => format!("{:.6}", v.timestamp()).typed(),
        }
    }
}
impl ObservedClass for Error {
    fn observed_class(&self) -> &'static str {
        match self.kind() {
            ErrorKind::Query if is_unique_query(self) && query_diagnostic(self).is_some() => {
                "Illuminate\\Database\\UniqueConstraintViolationException"
            }
            ErrorKind::Query if query_diagnostic(self).is_some() => {
                "Illuminate\\Database\\QueryException"
            }
            ErrorKind::InsufficientFunds => "Bavix\\Wallet\\Exceptions\\InsufficientFunds",
            ErrorKind::PackageExtension(name) => name,
            other => panic!("unmapped actual Error class observation: {other:?}"),
        }
    }
}
pub fn checkpoint_class<T: ObservedClass>(site: &str, value: T) -> T {
    if !recording() {
        return value;
    }
    push(site, "assertion", value.observed_class().typed());
    value
}
pub fn checkpoint_count<T>(site: &str, value: Vec<T>) -> Vec<T> {
    if !recording() {
        return value;
    }
    push(site, "assertion", value.len().typed());
    value
}
pub fn error_checkpoint<T>(site: &str, field: &str, error: &Error, value: T) -> T {
    if !recording() {
        return value;
    }
    if field == "caught_code" {
        // This is an assertion inside a source catch, not expectExceptionCode.
        observe(|state| record_error(state, error));
        let code = error
            .code()
            .parse::<i64>()
            .expect("source integer error code");
        assert_eq!(code.to_string(), error.code());
        push(site, "assertion", code.typed());
        return value;
    }
    let actual = match field {
        "class" => {
            observe(|state| record_error(state, error));
            actual_error_class(error)
        }
        "code" => error.code().into(),
        "message" => error.message().into(),
        _ => panic!("unmapped actual error field"),
    };
    push(site, "exception", actual.typed());
    value
}

fn error_class(kind: ErrorKind) -> String {
    match kind {
        ErrorKind::AmountInvalid => "Bavix\\Wallet\\Exceptions\\AmountInvalid".into(),
        ErrorKind::BalanceIsEmpty => "Bavix\\Wallet\\Exceptions\\BalanceIsEmpty".into(),
        ErrorKind::ConfirmedInvalid => "Bavix\\Wallet\\Exceptions\\ConfirmedInvalid".into(),
        ErrorKind::UnconfirmedInvalid => "Bavix\\Wallet\\Exceptions\\UnconfirmedInvalid".into(),
        ErrorKind::WalletOwnerInvalid => "Bavix\\Wallet\\Exceptions\\WalletOwnerInvalid".into(),
        ErrorKind::ProductEnded => "Bavix\\Wallet\\Exceptions\\ProductEnded".into(),
        ErrorKind::CartEmpty => "Bavix\\Wallet\\Internal\\Exceptions\\CartEmptyException".into(),
        ErrorKind::ModelNotFound => {
            "Bavix\\Wallet\\Internal\\Exceptions\\ModelNotFoundException".into()
        }
        ErrorKind::InsufficientFunds => "Bavix\\Wallet\\Exceptions\\InsufficientFunds".into(),
        ErrorKind::TransactionFailed => {
            "Bavix\\Wallet\\Internal\\Exceptions\\TransactionFailedException".into()
        }
        ErrorKind::Pdo => "PDOException".into(),
        ErrorKind::StateNotFound => {
            "Bavix\\Wallet\\Internal\\Exceptions\\StateNotFoundException".into()
        }
        ErrorKind::RecordNotFound => {
            "Bavix\\Wallet\\Internal\\Exceptions\\RecordNotFoundException".into()
        }

        ErrorKind::Runtime => "RuntimeException".into(),
        ErrorKind::Type => "TypeError".into(),
        ErrorKind::PackageExtension(name) => name.into(),
        other => format!("UNMAPPED::{other:?}"),
    }
}
fn is_unique_query(error: &Error) -> bool {
    error.kind() == ErrorKind::Query
        && error
            .native_error::<laravel::db::sqlx::Error>()
            .and_then(|native| native.as_database_error())
            .is_some_and(|database| database.is_unique_violation())
}
fn actual_error_class(error: &Error) -> String {
    // Distinguish a real configured Wallet query miss from a generic absent
    // database record. The comparator checks both unmodified native messages.
    if error.kind() == ErrorKind::RecordsNotFound
        && let Some(missing) = error.native_error::<laravel::model::ModelNotFound>()
        && missing.model == std::any::type_name::<crate::support::models::TestWallet>()
        && missing.key.is_none()
    {
        return "laravel::model::ModelNotFound".into();
    }
    if is_unique_query(error) && query_diagnostic(error).is_some() {
        "Illuminate\\Database\\UniqueConstraintViolationException".into()
    } else if error.kind() == ErrorKind::Query && query_diagnostic(error).is_some() {
        "Illuminate\\Database\\QueryException".into()
    } else {
        error_class(error.kind())
    }
}
fn query_diagnostic(error: &Error) -> Option<Value> {
    if error.kind() != ErrorKind::Query {
        return None;
    }
    let database = error
        .native_error::<laravel::db::sqlx::Error>()?
        .as_database_error()?;
    let query = error.native_error::<laravel::db::QueryError>()?;
    Some(
        json!({"kind":format!("{:?}",error.kind()),"code":error.code(),"message":error.message(),
        "origin":format!("{:?}",error.origin()),"driver_code":database.code(),
        "driver_kind":format!("{:?}",database.kind()),"driver_message":database.message(),
        "constraint":database.constraint(),"sql":query.query.sql,"connection":query.query.connection,
        "driver":format!("{:?}",query.query.driver),"bindings_count":query.query.bindings.len(),
        "bindings":query.query.bindings.iter().map(|binding|json!({"type_name":binding.type_name,"visible_debug":binding.value})).collect::<Vec<_>>(),
        "previous":error.previous().map(|prior|prior.message())}),
    )
}
fn record_error(state: &mut State, error: &Error) {
    if let Some(diagnostic) = query_diagnostic(error) {
        state
            .query_diagnostics
            .push(json!({"error_index":state.errors.len(),"diagnostic":diagnostic}));
    }
    state.errors.push(observed_error(error));
}
fn observed_error(error: &Error) -> Value {
    json!({"type":"error","value":{"class":actual_error_class(error),"message":error.message(),
        "code":error.code(),"previous":error.previous().map(observed_error)}})
}
fn push(site: &str, kind: &str, actual: Value) {
    observe(|state| {
        let index = state.counts.entry(site.into()).or_default();
        *index += 1;
        state.checkpoints.push(json!({"site":site,"label":format!("{site}::occurrence:{index}"),"kind":kind,"actual":actual}));
    });
}
pub fn checkpoint_ref<'a, T: Actual>(site: &str, mode: &str, value: &'a T) -> &'a T {
    checkpoint(site, mode, value)
}
pub fn checkpoint<T: Actual>(site: &str, mode: &str, value: T) -> T {
    if !recording() {
        return value;
    }
    let observed = match mode {
        "null_attribute" => json!({"type":"bool","value":value.typed()["type"] == "null"}),
        "presence" => json!({"type":"bool","value":value.present()}),
        "absence" => json!({"type":"bool","value":!value.present()}),
        "value" | "false" | "class" | "activity" => value.typed(),
        _ => panic!("unknown financial checkpoint mode"),
    };
    push(site, "assertion", observed);
    value
}
pub fn class_error(actual: &Error, kind: ErrorKind) -> ErrorKind {
    observe(|state| {
        assert_eq!(actual.kind(), kind);
        record_error(state, actual);
    });
    kind
}
pub fn error(
    sites: &[(&str, &str)],
    actual: Box<dyn std::error::Error + Send + Sync>,
) -> Box<dyn std::error::Error + Send + Sync> {
    if !recording() {
        return actual;
    }
    let error = actual
        .downcast_ref::<Error>()
        .expect("actual financial error must be a typed package carrier");
    observe(|state| record_error(state, error));
    for (site, field) in sites {
        let value = match *field {
            "class" => actual_error_class(error),
            "code" => error.code().into(),
            "message" => error.message().into(),
            _ => panic!("foreign error field"),
        };
        push(site, "exception", value.typed());
    }
    actual
}
pub fn pair<L: Actual, R: Actual>(site: &str, left: &L, right: &R) {
    push(
        site,
        "assertion",
        json!({"type":"array","value":[left.typed(),right.typed()]}),
    );
}
macro_rules! observed_ne {
    ($site:expr,$left:expr,$right:expr $(,)?) => {{
        let left = &$left;
        let right = &$right;
        crate::observer::pair($site, left, right);
        assert_ne!(*left, *right);
    }};
}
pub(crate) use observed_ne;
macro_rules! observed_ne_reversed {
    ($site:expr,$left:expr,$right:expr $(,)?) => {{
        let left = &$left;
        let right = &$right;
        // Role binding for Tax.pay CP2: PHP writes literal0 then actualbalance;
        // native source writes actualbalance then literal0. Observe both in source
        // role order while preserving native evaluation and its independent matcher.
        crate::observer::pair($site, right, left);
        assert_ne!(*left, *right);
    }};
}
pub(crate) use observed_ne_reversed;

macro_rules! row {
    ($name:ident {$($column:literal => $field:ident : $kind:ty),* $(,)?}) => {
        #[derive(laravel::db::FromRow)] struct $name { $(#[db(rename=$column)] $field:$kind),* }
        impl $name {fn value(self)->Value { json!({$($column:self.$field),*}) }}
    };
}
row!(WalletRow {"id"=>id:i64,"holder_type"=>holder_type:String,"holder_id"=>holder_id:i64,"name"=>name:String,"slug"=>slug:String,
    "uuid"=>uuid:String,"balance"=>balance:String,"decimal_places"=>decimal_places:i64,"meta"=>meta:Option<Value>});
row!(TransactionRow {"id"=>id:i64,"wallet_id"=>wallet_id:i64,"payable_type"=>payable_type:String,"payable_id"=>payable_id:i64,
    "type"=>kind:String,"amount"=>amount:String,"confirmed"=>confirmed:bool,"meta"=>meta:Option<Value>,"uuid"=>uuid:String});
row!(TransferRow {"id"=>id:i64,"from_id"=>from_id:i64,"to_id"=>to_id:i64,"deposit_id"=>deposit_id:i64,"withdraw_id"=>withdraw_id:i64,
    "status"=>status:String,"status_last"=>status_last:Option<String>,"discount"=>discount:String,"fee"=>fee:String,"uuid"=>uuid:String,"extra"=>extra:Option<Value>});
row!(PurchaseRow {"id"=>id:i64,"transfer_id"=>transfer_id:i64,"from_id"=>from_id:i64,"to_id"=>to_id:i64,"status"=>status:String});

fn configured_query_identity(identity: &jwallet::records::ModelIdentity) -> Value {
    // This describes the actual configured QUERY model. A missing query has no
    // produced record; the pinned factory and separate projection controls bind it.
    json!({"schema_version":1,"role":"configured_query_transfer",
        "rust_name":identity.rust_name(),"morph_alias":identity.morph_alias(),
        "declared_type_id":format!("{:?}",identity.type_id()),
        "compiled_test_transfer_type_id":format!("{:?}",std::any::TypeId::of::<crate::support::models::TestTransfer>()),
        "compiled_test_transfer_rust_name":std::any::type_name::<crate::support::models::TestTransfer>()})
}

pub struct Guard {
    active: bool,
}
impl Guard {
    pub async fn begin(case: &str) -> Self {
        let active = EXACT.is_some();
        if active {
            let cases: Value = serde_json::from_str(crate::CASES)
                .expect("actual generated financial case manifest");
            assert_eq!(
                cases
                    .as_array()
                    .unwrap()
                    .iter()
                    .filter(|row| row["case_id"] == case)
                    .count(),
                1
            );
            assert!(
                with_recorder(|recorder| recorder.ready),
                "financial event listeners not registered"
            );
            start(case);
        }
        Self { active }
    }
    pub async fn finish(self) -> laravel::Result<()> {
        if !self.active {
            return Ok(());
        }
        Box::pin(self.finish_io()).await
    }
    async fn finish_io(self) -> laravel::Result<()> {
        let tables = laravel::resolve::<jwallet::config::WalletTables>().await?;
        let wallets = laravel::db::table(tables.physical(&tables.wallet))
            .order_by(laravel::db::col("id").asc())
            .get::<WalletRow>()
            .await?
            .into_iter()
            .map(WalletRow::value)
            .collect::<Vec<_>>();
        let transactions = laravel::db::table(tables.physical(&tables.transaction))
            .order_by(laravel::db::col("id").asc())
            .get::<TransactionRow>()
            .await?
            .into_iter()
            .map(TransactionRow::value)
            .collect::<Vec<_>>();
        let transfers = laravel::db::table(tables.physical(&tables.transfer))
            .order_by(laravel::db::col("id").asc())
            .get::<TransferRow>()
            .await?
            .into_iter()
            .map(TransferRow::value)
            .collect::<Vec<_>>();
        let purchases = laravel::db::table(tables.physical(&tables.purchase))
            .order_by(laravel::db::col("id").asc())
            .get::<PurchaseRow>()
            .await?
            .into_iter()
            .map(PurchaseRow::value)
            .collect::<Vec<_>>();
        let sqlite_version = laravel::db::query!("SELECT sqlite_version()")
            .scalar::<String>()
            .await?
            .expect("actual SQLite version");
        let foreign_keys = laravel::db::query!("PRAGMA foreign_keys")
            .scalar::<i64>()
            .await?
            .expect("actual SQLite foreign-key setting");
        let connection = laravel::db::default_connection()?;
        let cache = laravel::resolve::<laravel::cache::CacheManager>().await?;
        let cache_store = cache
            .default_store()
            .expect("actual configured cache store");
        let state = take();
        let mut runtime = json!({"language":"rust","sqlite_version":sqlite_version,
            "database_driver":connection.driver_name(),"foreign_keys":foreign_keys,"cache_store":cache_store.name(),
            "configured_tables":{"prefix":tables.prefix,"wallet":tables.wallet,"transaction":tables.transaction,"transfer":tables.transfer,"purchase":tables.purchase}});
        if state.case
            == "Bavix\\Wallet\\Test\\Units\\Domain\\CartTest::test_model_not_found_exception"
        {
            let factories =
                laravel::resolve::<jwallet::records::ConfiguredRecordFactories>().await?;
            let route = factories.transfer_factory().route();
            let identity = route
                .model_identity
                .ok_or_else(|| laravel::Error::msg("configured transfer query identity missing"))?;
            runtime["configured_model_identity"] = configured_query_identity(&identity);
        }
        let constructor_report = json!({"schema":"jwallet-item-dto-constructors-v1","case_id":state.case,
            "constructor_invocations":state.constructors.len(),
            "distinct_native_addresses":state.constructors.iter().map(|v|v["native_identity"].as_str().expect("actual native address")).collect::<std::collections::BTreeSet<_>>().len(),
            "records":state.constructors});
        let report = json!({"case_id":state.case,"checkpoints":state.checkpoints,"errors":state.errors,"events":state.events,
            "tables":{"wallets":wallets,"transactions":transactions,"transfers":transfers,"purchases":purchases},
            "observer_ready":true,"complete":true,"runtime":runtime});
        let path = std::path::PathBuf::from(
            std::env::var_os("JWALLET_FINANCIAL_TRACE").expect("requested output"),
        );
        if path.is_symlink() || path.exists() {
            return Err(laravel::Error::new(
                500,
                std::io::Error::new(
                    std::io::ErrorKind::AlreadyExists,
                    "financial output must be fresh",
                ),
            ));
        }
        let objects_path = path.with_file_name("trace.objects.json");
        if objects_path.exists() || objects_path.is_symlink() {
            return Err(laravel::Error::msg(
                "constructor sidecar output must be fresh",
            ));
        }
        write_sidecar(
            &path.with_extension("query.json"),
            &json!({"schema":1,"case_id":state.case,"errors":state.query_diagnostics}),
        )?;
        let component_path = std::env::var_os("JWALLET_COMPONENT_DETAILS")
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|| path.with_extension("component.json"));
        write_sidecar(
            &component_path,
            &json!({"schema":1,"case_id":state.case,"details":take_component_details()}),
        )?;
        let mut objects = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(objects_path)?;
        objects.write_all(serde_json::to_string(&constructor_report)?.as_bytes())?;
        objects.write_all(b"\n")?;
        objects.flush()?;
        let mut output = OpenOptions::new().write(true).create_new(true).open(path)?;
        output.write_all(serde_json::to_string(&report)?.as_bytes())?;
        output.write_all(b"\n")?;
        output.flush()?;
        Ok(())
    }
}

#[cfg(test)]
mod class_projection_checks {
    use super::ObservedClass;
    use jwallet::records::{
        BaseTransactionRecordFactory, BaseWalletRecordFactory, RecordSeed,
        TransactionRecordFactory, TransactionRecordState, WalletRecordFactory, WalletRecordState,
    };
    use std::sync::Arc;

    #[laravel::test(app = crate::support::create_app)]
    async fn commerce_classes_follow_actual_persisted_payable_types(_app: laravel::Application) {
        use crate::support::{
            item_policies::{ItemDiscountFactory, ItemDiscountTaxFactory},
            user_multi::UserMultiFactory,
        };
        let discount = ItemDiscountFactory::create("actual-discount", 19, 2)
            .await
            .unwrap();
        let taxed = ItemDiscountTaxFactory::create("actual-discount-tax", 23, 3)
            .await
            .unwrap();
        let user = UserMultiFactory::create().await.unwrap();
        for (actual, expected) in [
            (
                &discount as &dyn std::any::Any,
                "Bavix\\Wallet\\Test\\Infra\\Models\\ItemDiscount",
            ),
            (
                &taxed as &dyn std::any::Any,
                "Bavix\\Wallet\\Test\\Infra\\Models\\ItemDiscountTax",
            ),
            (
                &user as &dyn std::any::Any,
                "Bavix\\Wallet\\Test\\Infra\\Models\\UserMulti",
            ),
        ] {
            assert_eq!(actual.observed_class(), expected);
        }
        let unknown: &dyn std::any::Any = &19_i64;
        assert!(
            std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| unknown.observed_class()))
                .is_err()
        );
    }

    #[test]
    fn transfer_class_follows_actual_configured_projection_and_rejects_unknown() {
        use jwallet::records::{
            BaseTransferRecordFactory, TransferRecord, TransferRecordFactory, TransferRecordState,
        };
        let state = Arc::new(TransferRecordState::from_seed(RecordSeed::empty()));
        let base = Arc::new(jwallet::models::Transfer::from_record(
            BaseTransferRecordFactory.make(state.clone()).unwrap(),
        ));
        let configured = Arc::new(jwallet::models::Transfer::from_record(
            crate::support::models::TestTransferFactory
                .make(state.clone())
                .unwrap(),
        ));
        assert!(Arc::ptr_eq(base.record_state().unwrap(), &state));
        assert!(Arc::ptr_eq(configured.record_state().unwrap(), &state));
        assert_eq!(base.observed_class(), "Bavix\\Wallet\\Models\\Transfer");
        assert_eq!(
            configured.observed_class(),
            "Bavix\\Wallet\\Test\\Infra\\PackageModels\\Transfer"
        );
        struct Unknown(Arc<TransferRecordState>);
        impl TransferRecord for Unknown {
            fn state(&self) -> &Arc<TransferRecordState> {
                &self.0
            }
            fn as_any(&self) -> &dyn std::any::Any {
                self
            }
        }
        let unknown = Arc::new(jwallet::models::Transfer::from_record(Arc::new(Unknown(
            state,
        ))));
        assert!(
            std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| unknown.observed_class()))
                .is_err()
        );
    }

    #[laravel::test(app = crate::support::create_app)]
    async fn user_confirm_class_is_the_actual_persisted_payable_projection(
        _app: laravel::Application,
    ) {
        let actual = crate::support::user_confirm::UserConfirmFactory::create()
            .await
            .unwrap();
        let any: &dyn std::any::Any = &actual;
        assert_eq!(
            any.observed_class(),
            "Bavix\\Wallet\\Test\\Infra\\Models\\UserConfirm"
        );
    }

    #[test]
    fn confirmation_errors_keep_the_actual_package_class_and_unknown_payables_are_rejected() {
        for (kind, class) in [
            (jwallet::ErrorKind::ConfirmedInvalid, "ConfirmedInvalid"),
            (jwallet::ErrorKind::UnconfirmedInvalid, "UnconfirmedInvalid"),
            (jwallet::ErrorKind::WalletOwnerInvalid, "WalletOwnerInvalid"),
        ] {
            assert_eq!(
                super::error_class(kind),
                format!("Bavix\\Wallet\\Exceptions\\{class}")
            );
        }
        let unknown: &dyn std::any::Any = &17_i64;
        assert!(
            std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| unknown.observed_class()))
                .is_err()
        );
    }

    #[test]
    fn transaction_class_follows_the_actual_configured_record_projection() {
        let state = Arc::new(TransactionRecordState::from_seed(RecordSeed::empty()));
        let base = Arc::new(jwallet::models::Transaction::from_record(
            BaseTransactionRecordFactory.make(state.clone()).unwrap(),
        ));
        let configured = Arc::new(jwallet::models::Transaction::from_record(
            crate::support::models::TestTransactionFactory
                .make(state.clone())
                .unwrap(),
        ));
        assert!(Arc::ptr_eq(base.record_state().unwrap(), &state));
        assert!(Arc::ptr_eq(configured.record_state().unwrap(), &state));
        assert_eq!(base.observed_class(), "Bavix\\Wallet\\Models\\Transaction");
        assert_eq!(
            configured.observed_class(),
            "Bavix\\Wallet\\Test\\Infra\\PackageModels\\Transaction"
        );
    }

    #[test]
    fn wallet_class_follows_the_actual_configured_record_projection() {
        let state = Arc::new(WalletRecordState::from_seed(RecordSeed::empty()));
        let base = Arc::new(jwallet::models::Wallet::from_record(
            BaseWalletRecordFactory.make(state.clone()).unwrap(),
        ));
        let configured = Arc::new(jwallet::models::Wallet::from_record(
            crate::support::models::TestWalletFactory
                .make(state.clone())
                .unwrap(),
        ));
        assert!(Arc::ptr_eq(base.record_state().unwrap(), &state));
        assert!(Arc::ptr_eq(configured.record_state().unwrap(), &state));
        assert_eq!(base.observed_class(), "Bavix\\Wallet\\Models\\Wallet");
        assert_eq!(
            configured.observed_class(),
            "Bavix\\Wallet\\Test\\Infra\\PackageModels\\Wallet"
        );
    }

    #[test]
    fn an_unknown_actual_record_projection_is_never_reported_as_the_base_class() {
        let state = Arc::new(WalletRecordState::from_seed(RecordSeed::empty()));
        let actual = Arc::new(jwallet::models::Wallet::from_record(
            crate::support::models::MyWalletFactory.make(state).unwrap(),
        ));
        let result =
            std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| actual.observed_class()));
        assert!(
            result.is_err(),
            "unknown projection must be rejected, not relabeled as BaseWallet"
        );
    }
}

#[cfg(test)]
mod model_identity_checks {
    use super::configured_query_identity;
    use crate::support::models::TestTransferFactory;
    use jwallet::records::{ModelIdentity, TransferRecordFactory};

    #[test]
    fn configured_query_descriptor_retains_actual_factory_identity_and_alias() {
        let route = TestTransferFactory.route();
        let identity = route
            .model_identity
            .expect("actual configured fixture route");
        let observed = configured_query_identity(&identity);
        println!("JWALLET_QUERY_MODEL_IDENTITY:{}", observed);
        assert_eq!(observed["role"], "configured_query_transfer");
        assert_eq!(
            observed["rust_name"],
            std::any::type_name::<crate::support::models::TestTransfer>()
        );
        assert_eq!(
            observed["declared_type_id"],
            observed["compiled_test_transfer_type_id"]
        );
        assert!(observed["morph_alias"].is_null());
        let aliased =
            configured_query_identity(&identity.with_morph_alias("merchant-return-transfer"));
        println!("JWALLET_QUERY_MODEL_ALIAS:{}", aliased);
        assert_eq!(aliased["morph_alias"], "merchant-return-transfer");
        assert_eq!(aliased["declared_type_id"], observed["declared_type_id"]);
    }

    #[test]
    fn unknown_declared_query_identity_is_preserved_instead_of_relabelled() {
        let actual = ModelIdentity::of::<crate::support::models::MyWallet>();
        let observed = configured_query_identity(&actual);
        println!("JWALLET_QUERY_MODEL_UNKNOWN:{}", observed);
        assert_eq!(
            observed["rust_name"],
            std::any::type_name::<crate::support::models::MyWallet>()
        );
        assert_ne!(
            observed["declared_type_id"],
            observed["compiled_test_transfer_type_id"]
        );
        assert_ne!(
            observed["rust_name"],
            observed["compiled_test_transfer_rust_name"]
        );
    }
}

#[cfg(test)]
mod relations_operator_checks {
    use super::*;
    use jwallet::records::{self, AttributeValue as A, TransactionRecordFactory};
    use std::sync::Arc;

    fn begin() {
        start("actual-operator-probe");
    }

    #[test]
    fn class_reference_preserves_actual_arc_downcast_and_live_state() {
        let state = Arc::new(records::TransactionRecordState::from_seed(
            records::RecordSeed::empty(),
        ));
        let actual = Arc::new(jwallet::models::Transaction::from_record(
            crate::support::models::TestTransactionFactory
                .make(state.clone())
                .unwrap(),
        ));
        begin();
        let retained = checkpoint_class_ref("actual-class", &actual);
        assert!(Arc::ptr_eq(retained, &actual));
        let record = retained
            .record::<crate::support::models::TestTransaction>()
            .unwrap();
        state.set_attribute("bank_method", A::Text("changed-after-observation".into()));
        assert_eq!(
            record.raw_bank_method(),
            Some(A::Text("changed-after-observation".into()))
        );
        assert!(Arc::ptr_eq(actual.record_state().unwrap(), &state));
        assert_eq!(
            take().checkpoints[0]["actual"],
            "Bavix\\Wallet\\Test\\Infra\\PackageModels\\Transaction".typed()
        );
    }

    #[test]
    fn vector_projection_keeps_actual_order_values_and_empty_array() {
        let actual = vec!["second".to_owned(), "first".to_owned()];
        begin();
        assert_eq!(checkpoint("items", "value", actual.clone()), actual);
        assert_eq!(
            checkpoint("empty", "value", Vec::<String>::new()),
            Vec::<String>::new()
        );
        let trace = take();
        assert_eq!(
            trace.checkpoints[0]["actual"],
            json!({"type":"array","value":["second".typed(),"first".typed()]})
        );
        assert_eq!(
            trace.checkpoints[1]["actual"],
            json!({"type":"array","value":[]})
        );
    }

    #[test]
    fn attribute_projection_reads_actual_variants_and_null_is_not_generic_option_presence() {
        for (value, expected) in [
            (A::Null, json!({"type":"null"})),
            (A::Bool(false), false.typed()),
            (A::Integer(-8), (-8_i64).typed()),
            (A::Text("008".into()), "008".typed()),
            (A::LegacyFloat(1.25), 1.25_f64.typed()),
            (
                A::Json(json!({"actual":[1,false,null]})),
                json!({"actual":[1,false,null]}).typed(),
            ),
        ] {
            assert_eq!(value.typed(), expected);
        }
        let date = laravel::time::Timestamp::new(1_700_000_000, 0)
            .unwrap()
            .to_zoned_datetime(laravel::time::tz::TimeZone::UTC);
        assert_eq!(
            A::DateTime(date.clone()).typed(),
            format!("{:.6}", date.timestamp()).typed()
        );
        begin();
        let null = Some(A::Null);
        let absent = None::<A>;
        let text = Some(A::Text("present".into()));
        assert_eq!(checkpoint("null", "null_attribute", null.clone()), null);
        assert_eq!(
            checkpoint("absent", "null_attribute", absent.clone()),
            absent
        );
        assert_eq!(checkpoint("text", "null_attribute", text.clone()), text);
        let trace = take();
        assert_eq!(
            trace
                .checkpoints
                .iter()
                .map(|p| p["actual"].clone())
                .collect::<Vec<_>>(),
            vec![true.typed(), true.typed(), false.typed()]
        );
    }

    #[test]
    fn error_projection_uses_actual_kind_or_alias_and_keeps_error_identity() {
        let previous = Error::runtime("retained previous");
        let actual = Error::from_parts(
            ErrorKind::InsufficientFunds,
            "actual failure",
            "16",
            jwallet::ErrorOrigin::Package,
            Some(previous.clone()),
        );
        let alias = Error::from_parts(
            ErrorKind::PackageExtension("Vendor\\ActualFailure"),
            "alias failure",
            "0",
            jwallet::ErrorOrigin::Package,
            None,
        );
        begin();
        let retained = checkpoint_class_ref("kind", &actual);
        assert!(retained.same_instance(&actual));
        assert!(retained.previous().unwrap().same_instance(&previous));
        assert!(checkpoint_class_ref("alias", &alias).same_instance(&alias));
        let trace = take();
        assert_eq!(
            trace.checkpoints[0]["actual"],
            "Bavix\\Wallet\\Exceptions\\InsufficientFunds".typed()
        );
        assert_eq!(
            trace.checkpoints[1]["actual"],
            "Vendor\\ActualFailure".typed()
        );
    }

    #[laravel::test(app=super::create_extension_app)]
    async fn extension_host_keeps_actual_transformer_sql_and_observed_events(
        _app: laravel::Application,
    ) {
        let buyer = crate::support::buyers::BuyerFactory::create()
            .await
            .unwrap();
        begin();
        let tx = buyer
            .deposit_with_options(1000, Some(json!({"bank_method":"observed-bank"})), true)
            .await
            .unwrap();
        let actual = checkpoint_class_ref("record", &tx)
            .record::<crate::support::models::TestTransaction>()
            .unwrap();
        assert_eq!(
            actual.raw_bank_method(),
            Some(A::Text("observed-bank".into()))
        );
        let tables = laravel::resolve::<jwallet::config::WalletTables>()
            .await
            .unwrap();
        let key = match tx.key() {
            Some(jwallet::state::WalletKey::Integer(n)) => n,
            other => panic!("actual SQL key: {other:?}"),
        };
        let sql = laravel::db::table(tables.physical(&tables.transaction))
            .filter(laravel::db::col("id").eq(key))
            .value::<String>("bank_method")
            .await
            .unwrap();
        assert_eq!(sql.as_deref(), Some("observed-bank"));
        let trace = take();
        assert_eq!(
            trace
                .events
                .iter()
                .filter(|e| e["kind"] == "TransactionCreated")
                .count(),
            1
        );
        assert_eq!(
            trace
                .events
                .iter()
                .filter(|e| e["kind"] == "BalanceUpdated")
                .count(),
            1
        );
        assert_eq!(
            trace.checkpoints[0]["actual"],
            "Bavix\\Wallet\\Test\\Infra\\PackageModels\\Transaction".typed()
        );
    }

    #[laravel::test(app=super::create_money_app)]
    async fn money_host_keeps_actual_factory_currency_and_record_class(_app: laravel::Application) {
        let buyer = crate::support::buyers::BuyerFactory::create()
            .await
            .unwrap();
        begin();
        let tx = buyer
            .deposit_with_options(777, Some(json!({"currency":"EUR"})), true)
            .await
            .unwrap();
        let actual = checkpoint_class_ref("record", &tx)
            .record::<crate::support::extensions::TransactionMoneyRecord>()
            .unwrap();
        assert_eq!(actual.currency().amount, "777");
        assert_eq!(actual.currency().currency, "EUR");
        let trace = take();
        assert_eq!(
            trace.checkpoints[0]["actual"],
            "Bavix\\Wallet\\Test\\Infra\\PackageModels\\TransactionMoney".typed()
        );
        assert_eq!(
            trace
                .events
                .iter()
                .filter(|e| e["kind"] == "TransactionCreated")
                .count(),
            1
        );
    }

    #[laravel::test(app=super::create_app)]
    async fn query_exception_projection_uses_actual_native_query_failure(
        _app: laravel::Application,
    ) {
        let owner = crate::support::user_multi::UserMultiFactory::create()
            .await
            .unwrap();
        let attributes = vec![("name".into(), A::Text("same actual slug".into()))];
        owner.create_wallet(attributes.clone()).await.unwrap();
        let error = match owner.create_wallet(attributes).await {
            Err(error) => error,
            Ok(_) => panic!("actual unique constraint did not reject duplicate"),
        };
        assert_eq!(error.kind(), ErrorKind::Query);
        let retained = error.clone();
        let database = error
            .native_error::<laravel::db::sqlx::Error>()
            .unwrap()
            .as_database_error()
            .unwrap();
        assert!(database.is_unique_violation());
        let query = error.native_error::<laravel::db::QueryError>().unwrap();
        assert!(std::ptr::eq(
            query,
            retained.native_error::<laravel::db::QueryError>().unwrap()
        ));
        let tables = laravel::resolve::<jwallet::config::WalletTables>()
            .await
            .unwrap();
        assert_eq!(
            laravel::db::table(tables.physical(&tables.wallet))
                .count()
                .await
                .unwrap(),
            1
        );
        println!(
            "JWALLET_ACTUAL_QUERY_FAILURE:{}",
            json!({"kind":format!("{:?}",error.kind()),"code":error.code(),"message":error.message(),"origin":format!("{:?}",error.origin()),"driver_code":database.code(),"driver_kind":format!("{:?}",database.kind()),"driver_message":database.message(),"constraint":database.constraint(),"sql":query.query.sql,"connection":query.query.connection,"driver":format!("{:?}",query.query.driver),"bindings_count":query.query.bindings.len(),"previous":error.previous().map(|e|e.message())})
        );
        begin();
        assert_eq!(
            error_checkpoint("query", "class", &error, error.kind()),
            ErrorKind::Query
        );
        assert!(error.same_instance(&retained));
        let trace = take();
        assert_eq!(
            trace.checkpoints[0]["actual"],
            "Illuminate\\Database\\UniqueConstraintViolationException".typed()
        );
        assert_eq!(trace.errors[0]["value"]["code"], error.code());
        assert_eq!(trace.errors[0]["value"]["message"], error.message());
        assert_eq!(trace.query_diagnostics[0]["error_index"], 0);
        assert_eq!(
            trace.query_diagnostics[0]["diagnostic"]["driver_code"],
            "2067"
        );
        assert_eq!(
            trace.query_diagnostics[0]["diagnostic"]["bindings_count"],
            query.query.bindings.len()
        );
        assert_eq!(
            trace.query_diagnostics[0]["diagnostic"]["bindings"]
                .as_array()
                .unwrap()
                .len(),
            query.query.bindings.len()
        );
        assert_eq!(
            trace.query_diagnostics[0]["diagnostic"]["message"],
            trace.errors[0]["value"]["message"]
        );
        assert_eq!(
            error.observed_class(),
            "Illuminate\\Database\\UniqueConstraintViolationException"
        );
        assert!(error_class(ErrorKind::External).starts_with("UNMAPPED::"));
        let unknown =
            Error::infrastructure(laravel::Error::msg("actual unregistered native failure"));
        assert!(
            std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| unknown.observed_class()))
                .is_err()
        );
    }
}

fn record_constructor(mut actual: Value) {
    observe(|state| {
        assert!(
            state.constructors.len() < 1024,
            "owned constructor diagnostic bound exceeded"
        );
        actual
            .as_object_mut()
            .expect("owned actual constructor diagnostic")
            .insert("invocation".into(), json!(state.constructors.len() + 1));
        state.constructors.push(actual);
    });
}

// SOURCE-ONLY finite insertion into the existing financial observer.
// Reuses the compiled/reviewed local Arc registry design. Never stores borrowed
// DTOs in app/static state; constructor diagnostics there are owned JSON only.
use jwallet::basket::{BasketKey, ItemDto, ItemDtoContract};
use std::sync::Arc;
type BasketEntry<'p> = (BasketKey, Arc<dyn ItemDtoContract + 'p>);
#[derive(Default)]
pub struct ItemRegistry<'p> {
    retained: Vec<Arc<ItemDto<'p>>>,
}
fn item_reference(id: usize) -> Value {
    json!({"type":"object","value":{
        "class":"Bavix\\Wallet\\Internal\\Dto\\ItemDto".typed(),
        "reference":id.typed()}})
}
impl<'p> ItemRegistry<'p> {
    // Concrete signature + complete-source inverse witness actual construction.
    // type_name is diagnostic, never class identity or a registry lookup key.
    pub fn witness(&mut self, construct: impl FnOnce() -> Arc<ItemDto<'p>>) -> Arc<ItemDto<'p>> {
        let actual = construct();
        let index = self
            .retained
            .iter()
            .position(|known| Arc::ptr_eq(known, &actual));
        let id = match index {
            Some(index) => index,
            None => {
                let index = self.retained.len();
                self.retained.push(actual.clone());
                index
            }
        };
        // Proposed private observer hook stores ONLY owned metadata and writes
        // trace.objects.json beside the actual trace at normal Guard completion.
        record_constructor(json!({"role":"actual-item-constructor","reference":id,
            "native_identity":format!("{:p}", Arc::as_ptr(&actual)),
            "rust_type":std::any::type_name::<ItemDto<'p>>() }));
        actual
    }
    fn current(&self, actual: Option<&BasketEntry<'p>>) -> Value {
        let Some((_, actual)) = actual else {
            return false.typed();
        };
        for (id, known) in self.retained.iter().enumerate() {
            let erased: Arc<dyn ItemDtoContract + 'p> = known.clone();
            if Arc::ptr_eq(&erased, actual) {
                return item_reference(id);
            }
        }
        panic!("actual returned DTO pointer was not witnessed");
    }
}
pub fn checkpoint_item_cursor<'v, 'p>(
    site: &str,
    registry: &ItemRegistry<'p>,
    actual: Option<&'v BasketEntry<'p>>,
) -> Option<&'v BasketEntry<'p>> {
    if recording() {
        push(site, "assertion", registry.current(actual));
    }
    actual
}
pub fn checkpoint_basket_key_ref<'a>(site: &str, actual: &'a BasketKey) -> &'a BasketKey {
    if recording() {
        let typed = match actual {
            BasketKey::Integer(value) => value.typed(),
            BasketKey::Text(value) => value.typed(),
        };
        push(site, "assertion", typed);
    }
    actual
}
pub fn checkpoint_empty_items<'p>(
    site: &str,
    actual: Vec<BasketEntry<'p>>,
) -> Vec<BasketEntry<'p>> {
    if recording() {
        assert!(
            actual.is_empty(),
            "nonempty items need a reviewed object graph projection"
        );
        push(site, "assertion", json!({"type":"array","value":[]}));
    }
    actual
}
pub fn checkpoint_any_class<'a>(
    site: &str,
    actual: &'a dyn std::any::Any,
) -> &'a dyn std::any::Any {
    checkpoint_class(site, actual)
}
impl ObservedClass for jwallet::models::Wallet {
    fn observed_class(&self) -> &'static str {
        if self
            .record::<crate::support::models::TestWallet>()
            .is_some()
        {
            "Bavix\\Wallet\\Test\\Infra\\PackageModels\\Wallet"
        } else if self
            .record::<jwallet::records::BaseWalletRecord>()
            .is_some()
        {
            "Bavix\\Wallet\\Models\\Wallet"
        } else {
            panic!("unmapped actual receiving-wallet record type");
        }
    }
}
// Required explicit error_class branch: ErrorKind::Pdo => "PDOException".into().
// record_constructor remains a proposed integration hook, not a fake implementation.
// Its source/control gate must retain raw actual addresses and constructor counts,
// while paired checkpoints compare only proven class + first-seen reference graph.

#[cfg(test)]
mod balance_basket_operator_checks {
    use super::*;
    use jwallet::records::WalletRecordFactory;
    fn begin() {
        start("actual-basket-operator");
    }
    // UNREGISTERED/UNCOMPILED observation-only controls to place inside observer tests.
    // These exercise real borrowed DTOs; no SQL, Any/'static DTO erasure or wallet behavior.
    #[test]
    fn actual_item_registry_distinguishes_instances_not_quantities_or_caller_keys() {
        let item = crate::support::items::Item::new();
        let mut registry = ItemRegistry::default();
        let first = registry.witness(|| Arc::new(ItemDto::new(&item, 24, None, None)));
        let same = registry.witness(|| first.clone());
        let different = registry.witness(|| Arc::new(ItemDto::new(&item, 24, None, None)));
        let one: BasketEntry<'_> = (BasketKey::Integer(99), first);
        let alias: BasketEntry<'_> = (BasketKey::Integer(-7), same);
        let two: BasketEntry<'_> = (BasketKey::Integer(99), different);
        assert_eq!(registry.current(Some(&one)), item_reference(0));
        assert_eq!(registry.current(Some(&alias)), item_reference(0));
        assert_eq!(registry.current(Some(&two)), item_reference(1));
        assert_eq!(registry.current(None), false.typed());
        let unknown: BasketEntry<'_> = (
            BasketKey::Integer(99),
            Arc::new(ItemDto::new(&item, 24, None, None)),
        );
        assert!(
            std::panic::catch_unwind(std::panic::AssertUnwindSafe(
                || registry.current(Some(&unknown))
            ))
            .is_err()
        );
    }
    #[test]
    fn actual_constructor_executes_once_and_observation_preserves_cursor_reference() {
        let item = crate::support::items::Item::new();
        let calls = std::cell::Cell::new(0);
        let mut registry = ItemRegistry::default();
        let object = registry.witness(|| {
            calls.set(calls.get() + 1);
            Arc::new(ItemDto::new(&item, 24, None, None))
        });
        assert_eq!(calls.get(), 1);
        let entry: BasketEntry<'_> = (BasketKey::Integer(0), object.clone());
        let current = Some(&entry);
        let returned = checkpoint_item_cursor("operator-cursor", &registry, current);
        assert!(std::ptr::eq(returned.unwrap(), &entry));
        let actual = &returned.unwrap().1;
        let erased: Arc<dyn ItemDtoContract + '_> = object;
        assert!(Arc::ptr_eq(actual, &erased));
        assert_eq!(calls.get(), 1);
    }
    // Additional activation controls required: scoped trace records are actual keys/
    // class/references, paired wrong-alias graph rejects, registry diagnostics contain
    // actual native addresses, and the pure PHP witness rejects an unwitnessed object.

    #[test]
    fn active_alias_graph_and_diagnostics_follow_actual_arcs_after_borrowed_product_drops() {
        let (diagnostics, observations) = {
            let item = crate::support::items::Item::new();
            begin();
            let calls = std::cell::Cell::new(0);
            let mut registry = ItemRegistry::default();
            let first = registry.witness(|| {
                calls.set(calls.get() + 1);
                Arc::new(ItemDto::new(&item, 24, None, None))
            });
            let alias = registry.witness(|| {
                calls.set(calls.get() + 1);
                first.clone()
            });
            let distinct = registry.witness(|| {
                calls.set(calls.get() + 1);
                Arc::new(ItemDto::new(&item, 24, None, None))
            });
            let first_address = format!("{:p}", Arc::as_ptr(&first));
            let distinct_address = format!("{:p}", Arc::as_ptr(&distinct));
            let one: BasketEntry<'_> = (BasketKey::Integer(42), first);
            let same: BasketEntry<'_> = (BasketKey::Text("different caller key".into()), alias);
            let two: BasketEntry<'_> = (BasketKey::Integer(42), distinct);
            assert_eq!(calls.get(), 3);
            let actual_graph = vec![registry.current(Some(&one)), registry.current(Some(&two))];
            let wrong_alias_graph =
                vec![registry.current(Some(&one)), registry.current(Some(&same))];
            assert_ne!(actual_graph, wrong_alias_graph);
            let returned = checkpoint_item_cursor("cursor", &registry, Some(&two));
            assert!(std::ptr::eq(returned.unwrap(), &two));
            checkpoint_item_cursor("end", &registry, None);
            let captured = take();
            assert_eq!(captured.constructors.len(), 3);
            assert_eq!(
                captured
                    .constructors
                    .iter()
                    .map(|v| v["reference"].as_u64().unwrap())
                    .collect::<Vec<_>>(),
                vec![0, 0, 1]
            );
            assert_eq!(captured.constructors[0]["native_identity"], first_address);
            assert_eq!(captured.constructors[1]["native_identity"], first_address);
            assert_eq!(
                captured.constructors[2]["native_identity"],
                distinct_address
            );
            assert_ne!(first_address, distinct_address);
            assert_eq!(captured.checkpoints[1]["actual"], false.typed());
            assert!(
                captured
                    .constructors
                    .iter()
                    .all(|v| v["rust_type"] == std::any::type_name::<ItemDto<'_>>())
            );
            (captured.constructors, captured.checkpoints)
        };
        // Only owned values survive; no Product/DTO borrow enters static/app storage.
        assert_eq!(
            serde_json::from_str::<Value>(&serde_json::to_string(&diagnostics).unwrap())
                .unwrap()
                .as_array()
                .unwrap()
                .len(),
            3
        );
        assert_eq!(observations[0]["actual"], item_reference(1));
    }

    #[test]
    fn active_empty_items_projection_rejects_nonempty_without_losing_identity_when_disabled() {
        let item = crate::support::items::Item::new();
        let actual = Arc::new(ItemDto::new(&item, 1, None, None));
        let entry: BasketEntry<'_> = (BasketKey::Integer(7), actual.clone());
        begin();
        let failure = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            checkpoint_empty_items("nonempty", vec![entry])
        }));
        assert!(failure.is_err());
        assert!(take().checkpoints.is_empty());
        let erased: Arc<dyn ItemDtoContract + '_> = actual;
        let returned =
            checkpoint_empty_items("disabled", vec![(BasketKey::Integer(7), erased.clone())]);
        assert!(Arc::ptr_eq(&returned[0].1, &erased));
        begin();
        assert!(checkpoint_empty_items("empty", vec![]).is_empty());
        assert_eq!(
            take().checkpoints[0]["actual"],
            json!({"type":"array","value":[]})
        );
    }

    #[laravel::test(app=crate::support::create_app)]
    async fn borrowed_keys_any_models_and_receiving_wallet_projection_keep_actual_references(
        _app: laravel::Application,
    ) {
        let key = BasketKey::Text("actual-key".into());
        let model = crate::support::user_multi::UserMultiFactory::create()
            .await
            .unwrap();
        let record = Arc::new(jwallet::records::WalletRecordState::from_seed(
            jwallet::records::RecordSeed::empty(),
        ));
        let wallet = jwallet::models::Wallet::from_record(
            jwallet::records::BaseWalletRecordFactory
                .make(record)
                .unwrap(),
        );
        begin();
        assert!(std::ptr::eq(checkpoint_basket_key_ref("key", &key), &key));
        let erased: &dyn std::any::Any = &model;
        assert!(std::ptr::eq(checkpoint_any_class("model", erased), erased));
        assert!(std::ptr::eq(
            checkpoint_class_ref("wallet", &wallet),
            &wallet
        ));
        let trace = take();
        assert_eq!(trace.checkpoints[0]["actual"], "actual-key".typed());
        assert_eq!(
            trace.checkpoints[1]["actual"],
            "Bavix\\Wallet\\Test\\Infra\\Models\\UserMulti".typed()
        );
        assert_eq!(
            trace.checkpoints[2]["actual"],
            "Bavix\\Wallet\\Models\\Wallet".typed()
        );
    }

    #[test]
    fn pdo_category_projection_keeps_actual_empty_payload_and_previous_identity() {
        let previous = Error::runtime("actual prior native marker");
        let actual = Error::from_parts(
            ErrorKind::Pdo,
            "",
            "0",
            jwallet::ErrorOrigin::External,
            Some(previous.clone()),
        );
        begin();
        assert_eq!(
            error_checkpoint("pdo", "class", &actual, actual.kind()),
            ErrorKind::Pdo
        );
        let trace = take();
        assert_eq!(trace.checkpoints[0]["actual"], "PDOException".typed());
        assert_eq!(actual.message(), "");
        assert_eq!(actual.code(), "0");
        assert!(actual.previous().unwrap().same_instance(&previous));
        assert!(error_class(ErrorKind::External).starts_with("UNMAPPED::"));
    }
}

fn write_sidecar(path: &std::path::Path, value: &Value) -> laravel::Result<()> {
    if path.exists() || path.is_symlink() {
        return Err(laravel::Error::msg("observer sidecar must be fresh"));
    }
    let mut file = OpenOptions::new().write(true).create_new(true).open(path)?;
    file.write_all(serde_json::to_string(value)?.as_bytes())?;
    file.write_all(b"\n")?;
    file.flush()?;
    Ok(())
}

pub fn checkpoint_option_ref<'a, T>(site: &str, value: &'a Option<T>) -> &'a Option<T> {
    if recording() {
        push(site, "assertion", value.is_some().typed());
    }
    value
}
fn state_fields_typed(value: &jwallet::state::StateFields) -> Value {
    if value.is_empty() {
        json!({"type":"array","value":[]})
    } else {
        json!({"type":"map","value":value.iter().map(|(key,value)|
            json!({"key":key.typed(),"value":value.typed()})).collect::<Vec<_>>()})
    }
}
pub fn checkpoint_fields(
    site: &str,
    value: jwallet::state::StateFields,
) -> jwallet::state::StateFields {
    if recording() {
        push(site, "assertion", state_fields_typed(&value));
    }
    value
}
pub fn checkpoint_keys_ref<'a>(
    site: &str,
    value: &'a Vec<Option<jwallet::state::WalletKey>>,
) -> &'a Vec<Option<jwallet::state::WalletKey>> {
    if recording() {
        push(
            site,
            "assertion",
            json!({"type":"array","value":value.iter().map(Actual::typed).collect::<Vec<_>>()}),
        );
    }
    value
}
pub fn checkpoint_empty_snapshot(
    site: &str,
    value: jwallet::state::StateSnapshot,
) -> jwallet::state::StateSnapshot {
    // This one source checkpoint compares an actual reset snapshot to [].
    // A nonempty snapshot needs its own reviewed shape and cannot be collapsed.
    if recording() {
        assert!(
            value.is_empty(),
            "nonempty state snapshot has no approved observation projection"
        );
        push(site, "assertion", json!({"type":"array","value":[]}));
    }
    value
}
pub fn checkpoint_native_error(site: &str, value: Error) -> Error {
    observe(|state| {
        record_error(state, &value);
    });
    if recording() {
        push(site, "exception", actual_error_class(&value).typed());
    }
    value
}

fn component_detail(value: Value) {
    with_recorder(|recorder| recorder.component_details.push(value));
}
pub fn take_component_details() -> Vec<Value> {
    with_recorder(|recorder| std::mem::take(&mut recorder.component_details))
}
fn typed_component_map(entries: Vec<(&str, Value)>) -> Value {
    json!({"type":"map","value":entries.into_iter().map(|(key,value)|json!({"key":key.typed(),"value":value})).collect::<Vec<_>>()})
}
pub fn checkpoint_invocations_ref<'a>(
    site: &str,
    actual: &'a Vec<(jwallet::transfer::TransferStatus, Vec<i64>)>,
) -> &'a Vec<(jwallet::transfer::TransferStatus, Vec<i64>)> {
    let value = component_invocations_value(actual);
    push(site, "assertion", value);
    actual
}
fn component_invocations_value(actual: &[(jwallet::transfer::TransferStatus, Vec<i64>)]) -> Value {
    let calls=actual.iter().map(|(status,ids)|json!({"type":"array","value":[status.typed(),json!({"type":"array","value":ids.iter().map(Actual::typed).collect::<Vec<_>>()})]})).collect::<Vec<_>>();
    typed_component_map(vec![
        ("count", actual.len().typed()),
        ("calls", json!({"type":"array","value":calls})),
    ])
}
pub fn checkpoint_bookkeeping_ref<'a>(
    site: &str,
    actual: &'a Vec<(String, String)>,
) -> &'a Vec<(String, String)> {
    let value = component_bookkeeping_value(actual);
    push(site, "assertion", value);
    actual
}
fn component_bookkeeping_value(actual: &[(String, String)]) -> Value {
    let mut keys = std::collections::HashSet::new();
    assert!(
        actual.iter().all(|(key, _)| keys.insert(key.as_str())),
        "ambiguous actual bookkeeping UUID map"
    );
    if actual.is_empty() {
        json!({"type":"array","value":[]})
    } else {
        json!({"type":"map","value":actual.iter().map(|(key,value)|json!({"key":key.typed(),"value":value.typed()})).collect::<Vec<_>>()})
    }
}
pub fn checkpoint_json_ref<'a>(site: &str, actual: &'a Value) -> &'a Value {
    push(site, "assertion", actual.typed());
    actual
}
pub fn checkpoint_attribute(
    site: &str,
    mode: &str,
    actual: Option<jwallet::records::AttributeValue>,
) -> Option<jwallet::records::AttributeValue> {
    let value = match &actual {
        None | Some(jwallet::records::AttributeValue::Null) => json!({"type":"null"}),
        Some(jwallet::records::AttributeValue::Text(value)) => value.typed(),
        _ => panic!("unmapped actual component metadata attribute variant"),
    };
    let observed = match mode {
        "absence" => actual
            .as_ref()
            .is_none_or(|v| matches!(v, jwallet::records::AttributeValue::Null))
            .typed(),
        "value" => value,
        _ => panic!("unknown actual attribute observation"),
    };
    push(site, "assertion", observed);
    actual
}
pub fn checkpoint_deferred_provider_ref<'a, T: jwallet::DeferredServiceProvider + 'static>(
    site: &str,
    actual: &'a T,
) -> &'a T {
    // Source expects the interface, but observes the actual concrete provider.
    // Both the native bound AND concrete instance TypeId are mandatory evidence.
    assert_eq!(
        std::any::TypeId::of::<T>(),
        std::any::TypeId::of::<jwallet::JwalletServiceProvider>()
    );
    component_detail(
        json!({"site":site,"native_type":std::any::type_name::<T>(),"native_type_id":format!("{:?}",std::any::TypeId::of::<T>())}),
    );
    push(
        site,
        "assertion",
        "Bavix\\Wallet\\WalletServiceProvider".typed(),
    );
    actual
}
pub fn checkpoint_descriptors(
    site: &str,
    actual: Vec<jwallet::ServiceDescriptor>,
) -> Vec<jwallet::ServiceDescriptor> {
    component_detail(
        json!({"site":site,"descriptors":actual.iter().map(|v|json!({"rust_type":format!("{:?}",v.rust_type),"lifetime":format!("{:?}",v.lifetime)})).collect::<Vec<_>>()}),
    );
    push(site, "assertion", (!actual.is_empty()).typed());
    actual
}
fn next_occurrence(site: &str) -> usize {
    with_recorder(|recorder| {
        recorder
            .state
            .as_ref()
            .and_then(|state| state.counts.get(site))
            .copied()
            .unwrap_or(0)
            + 1
    })
}
pub fn checkpoint_reached<F: FnOnce()>(site: &str, original: F) {
    original();
    // push's occurrence counter witnesses actual execution, not a source literal.
    let count = next_occurrence(site);
    push(site, "assertion", count.typed());
}

// Append as finite operator tests in the observer module after integration.
// These are observer controls on actual inputs, not PHP observations or wallet
// parity evidence. They intentionally exercise the real helper functions.
#[cfg(test)]
mod component_projection_controls {
    use super::*;
    use jwallet::transfer::TransferStatus;
    use jwallet::{DeferredServiceProvider, JwalletServiceProvider};
    #[test]
    fn invocation_projection_reads_actual_count_status_ids_and_order() {
        let actual = vec![(TransferStatus::Refund, vec![2, 1])];
        let value = component_invocations_value(&actual);
        assert_eq!(value["value"][0]["value"], 1usize.typed());
        assert_eq!(
            value["value"][1]["value"]["value"][0]["value"][0],
            TransferStatus::Refund.typed()
        );
        assert_eq!(
            value["value"][1]["value"]["value"][0]["value"][1]["value"],
            json!([2i64.typed(), 1i64.typed()])
        );
        assert_ne!(value, component_invocations_value(&[]));
        assert!(std::ptr::eq(
            checkpoint_invocations_ref("component:actual", &actual),
            &actual
        ));
    }
    #[test]
    fn bookkeeping_projection_preserves_actual_uuid_bytes_amounts_and_order() {
        let actual = vec![
            ("second-live-uuid".into(), "0005.00".into()),
            ("first-live-uuid".into(), "-2".into()),
        ];
        let value = component_bookkeeping_value(&actual);
        assert_eq!(value["value"][0]["key"], "second-live-uuid".typed());
        assert_eq!(value["value"][0]["value"], "0005.00".typed());
        assert_eq!(value["value"][1]["value"], "-2".typed());
        assert!(std::ptr::eq(
            checkpoint_bookkeeping_ref("component:map", &actual),
            &actual
        ));
        assert!(
            std::panic::catch_unwind(|| component_bookkeeping_value(&[
                ("a".into(), "1".into()),
                ("a".into(), "2".into())
            ]))
            .is_err()
        );
    }
    #[test]
    fn json_and_attribute_helpers_retain_the_actual_owned_operand() {
        let actual = json!({"projection":true});
        assert!(std::ptr::eq(
            checkpoint_json_ref("component:json", &actual),
            &actual
        ));
        let value = checkpoint_attribute(
            "component:raw",
            "value",
            Some(jwallet::records::AttributeValue::Text(
                "{\"projection\":true}".into(),
            )),
        );
        assert!(
            matches!(value,Some(jwallet::records::AttributeValue::Text(v))if v=="{\"projection\":true}")
        );
        assert!(checkpoint_attribute("component:none", "absence", None).is_none());
        assert!(matches!(
            checkpoint_attribute(
                "component:null",
                "absence",
                Some(jwallet::records::AttributeValue::Null)
            ),
            Some(jwallet::records::AttributeValue::Null)
        ));
    }
    #[test]
    fn provider_projection_uses_the_actual_concrete_trait_bound_instance() {
        let actual = JwalletServiceProvider;
        assert!(std::ptr::eq(
            checkpoint_deferred_provider_ref("component:provider", &actual),
            &actual
        ));
        let descriptors = actual.provides();
        let expected = descriptors.clone();
        assert_eq!(
            checkpoint_descriptors("component:descriptors", descriptors),
            expected
        );
        assert!(!expected.is_empty());
        let raw = take_component_details();
        assert!(
            raw.iter()
                .any(|v| v["native_type"] == std::any::type_name::<JwalletServiceProvider>())
        );
    }
    #[test]
    fn reached_executes_original_once_and_never_reports_after_a_panic() {
        let mut calls = 0;
        checkpoint_reached("component:reach", || {
            calls += 1;
            assert_eq!(calls, 1)
        });
        assert_eq!(calls, 1);
        let result = std::panic::catch_unwind(|| {
            checkpoint_reached("component:unreached", || panic!("actual assertion failure"))
        });
        assert!(result.is_err());
    }
}

#[cfg(test)]
mod event_projection_controls {
    use super::*;
    fn begin() {
        start("actual-event-operators");
    }
    #[test]
    fn fields_keys_and_opaque_optional_date_keep_actual_values_and_borrows() {
        let fields = vec![
            ("balance".into(), "0005.00".into()),
            ("name".into(), "actual".into()),
        ];
        let keys = vec![
            Some(jwallet::state::WalletKey::Integer(4)),
            None,
            Some(jwallet::state::WalletKey::Text("live-key".into())),
        ];
        let date = Some(
            "2010-01-28T15:00:00+02:00[+02:00]"
                .parse::<laravel::time::ZonedDateTime>()
                .unwrap(),
        );
        begin();
        assert_eq!(checkpoint_fields("fields", fields.clone()), fields);
        assert!(std::ptr::eq(checkpoint_keys_ref("keys", &keys), &keys));
        assert!(std::ptr::eq(checkpoint_option_ref("date", &date), &date));
        let t = take();
        assert_eq!(
            t.checkpoints[0]["actual"]["value"][0]["value"],
            "0005.00".typed()
        );
        assert_eq!(
            t.checkpoints[1]["actual"]["value"],
            json!([4i64.typed(),{"type":"null"},"live-key".typed()])
        );
        assert_eq!(t.checkpoints[2]["actual"], true.typed());
    }
    #[test]
    fn snapshot_only_reports_empty_after_real_empty_check_and_preserves_nonempty_failure() {
        begin();
        assert!(checkpoint_empty_snapshot("empty", vec![]).is_empty());
        let entry = jwallet::state::StateEntry {
            wallet_id: jwallet::state::WalletKey::Integer(8),
            before: vec![],
            after: vec![],
        };
        let r = std::panic::catch_unwind(|| {
            checkpoint_empty_snapshot("nonempty", vec![("actual-uuid".into(), entry)])
        });
        assert!(r.is_err());
        assert_eq!(take().checkpoints.len(), 1);
    }
    #[test]
    fn owned_listener_error_is_borrowed_for_fields_and_returned_same_instance() {
        let actual = Error::from_parts(
            ErrorKind::StateNotFound,
            "actual state key missing",
            "7",
            jwallet::ErrorOrigin::Package,
            None,
        );
        let marker = actual.clone();
        begin();
        let returned = checkpoint_native_error("class", actual);
        assert!(returned.same_instance(&marker));
        assert_eq!(
            error_checkpoint("message", "message", &returned, returned.message()),
            marker.message()
        );
        assert_eq!(
            error_checkpoint("code", "code", &returned, returned.code()),
            marker.code()
        );
        let t = take();
        assert_eq!(t.errors[0]["value"]["message"], marker.message());
        assert_eq!(
            t.checkpoints[0]["actual"],
            "Bavix\\Wallet\\Internal\\Exceptions\\StateNotFoundException".typed()
        );
    }
}

#[cfg(test)]
mod query_diagnostic_controls {
    use super::*;
    #[laravel::test(app=crate::support::create_app)]
    async fn actual_nonunique_sql_failure_stays_generic_and_missing_carriers_have_no_witness(
        _app: laravel::Application,
    ) {
        let actual = jwallet::models::Wallet::query()
            .update(json!({"actual_missing_observer_column":"actual"}))
            .await
            .unwrap_err();
        assert_eq!(actual.kind(), ErrorKind::Query);
        let driver = actual
            .native_error::<laravel::db::sqlx::Error>()
            .unwrap()
            .as_database_error()
            .unwrap();
        assert!(!driver.is_unique_violation());
        assert_eq!(
            actual_error_class(&actual),
            "Illuminate\\Database\\QueryException"
        );
        let diagnostic = query_diagnostic(&actual).unwrap();
        assert_eq!(diagnostic["message"], actual.message());
        assert_eq!(diagnostic["driver_message"], driver.message());
        let generic = Error::from_parts(
            ErrorKind::Query,
            "actual typed carrier unavailable",
            "0",
            jwallet::ErrorOrigin::External,
            None,
        );
        assert!(query_diagnostic(&generic).is_none());
        assert!(actual_error_class(&generic).starts_with("UNMAPPED::Query"));
        assert!(
            actual_error_class(&Error::infrastructure(laravel::Error::msg(
                "unknown native failure"
            )))
            .starts_with("UNMAPPED::")
        );
    }
}

pub fn checkpoint_unreached<F: FnOnce()>(site: &str, original: F) {
    let count = next_occurrence(site);
    push(site, "assertion", count.typed());
    original();
}

#[cfg(test)]
mod caught_sentinel_control {
    use super::*;
    #[test]
    fn actual_unexpected_sentinel_frame_precedes_the_original_caught_panic() {
        assert!(!recording());
        start("component-unit");
        let result = std::panic::catch_unwind(|| {
            checkpoint_unreached("component-unit::checkpoint:2", || {
                panic!("unexpected reach")
            })
        });
        let actual = take();
        assert!(result.is_err());
        assert_eq!(actual.counts.get("component-unit::checkpoint:2"), Some(&1));
        assert_eq!(actual.checkpoints.len(), 1);
        assert_eq!(actual.checkpoints[0]["actual"], 1usize.typed());
        assert_eq!(
            actual.checkpoints[0]["site"],
            "component-unit::checkpoint:2"
        );
        // The real component validator must reject this observed frame because
        // its original case metadata declares CP2 unreached. No false literal
        // was substituted as observed financial data.
    }
}

#[test]
fn parallel_operator_probes_never_share_state_or_sidecars() {
    start("outer");
    push("outer", "assertion", true.typed());
    component_detail(json!("outer"));
    std::thread::spawn(|| {
        assert!(!recording());
        push("inactive", "assertion", false.typed());
        assert!(take_component_details().is_empty());
        start("inner");
        push("inner", "assertion", 2i64.typed());
        component_detail(json!("inner"));
        let inner = take();
        assert_eq!(inner.case, "inner");
        assert_eq!(inner.checkpoints.len(), 1);
        assert_eq!(inner.checkpoints[0]["site"], "inner");
        assert_eq!(take_component_details(), vec![json!("inner")]);
    })
    .join()
    .unwrap();
    let outer = take();
    assert_eq!(outer.case, "outer");
    assert_eq!(outer.checkpoints.len(), 1);
    assert_eq!(outer.checkpoints[0]["site"], "outer");
    assert_eq!(take_component_details(), vec![json!("outer")]);
}
