//! Explicit per-application materialized PHP fixture inputs, never wallet outputs.
#[path = "../../tools/fixture-tape/rust/reader.rs"]
mod reader;
use super::{
    buyers::{Buyer, BuyerFactory},
    items::{Item, ItemFactory, ItemMeta, ItemMetaFactory, MaterializedItemFixture},
    native_fixtures::MaterializedUserFixture,
};
use reader::{CaseInputs, FixtureEntry};
pub use reader::{RawAttribute, RawValue};
use std::{
    future::Future,
    path::Path,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
};
pub type FixtureError = Box<dyn std::error::Error + Send + Sync>;
fn failure(message: impl Into<String>) -> FixtureError {
    std::io::Error::other(message.into()).into()
}
#[derive(Default)]
pub struct FixtureInputRegistry {
    active: AtomicBool,
    poisoned: AtomicBool,
}
struct Session {
    inputs: CaseInputs,
    fixture_cursor: usize,
    entropy_cursor: usize,
    inflight: bool,
    violation: Option<String>,
    roundtrips: Vec<RoundTripEvidence>,
}
#[derive(Clone, Debug)]
pub struct RoundTripEvidence {
    pub php_class: String,
    pub native_stored_row: Vec<RawAttribute>,
    pub datetime_mapping: &'static str,
}
pub struct FixtureCase {
    registry: Arc<FixtureInputRegistry>,
    state: Mutex<Session>,
    finished: bool,
}

pub async fn begin_case(case_id: &str) -> Result<FixtureCase, FixtureError> {
    begin_indexed_case(case_id, false).await
}
async fn begin_indexed_case(case_id: &str, candidate: bool) -> Result<FixtureCase, FixtureError> {
    let registry: Arc<FixtureInputRegistry> =
        laravel::resolve::<FixtureInputRegistry>().await?.into();
    if registry.poisoned.load(Ordering::SeqCst) {
        return Err(failure("previous fixture session failed or was abandoned"));
    }
    if registry.active.swap(true, Ordering::SeqCst) {
        registry.poisoned.store(true, Ordering::SeqCst);
        return Err(failure(
            "a fixture session is already active in this application",
        ));
    }
    let loaded = (|| {
        let selected = if candidate {
            reader::CAPTURED_CASES
                .iter()
                .find(|case| case.case_id == case_id)
        } else {
            reader::adopted_cases().find(|case| case.case_id == case_id)
        }
        .ok_or_else(|| failure("case is absent from the reviewed fixture index"))?;
        let catalog_member = if candidate {
            reader::CAPTURED_CATALOGS.iter().any(|catalog| {
                catalog.relative_path == selected.catalog.relative_path
                    && catalog.sha256 == selected.catalog.sha256
            })
        } else {
            reader::REVIEWED_CATALOGS
                .iter()
                .chain(reader::CAPTURED_CATALOGS)
                .any(|catalog| {
                    catalog.relative_path == selected.catalog.relative_path
                        && catalog.sha256 == selected.catalog.sha256
                })
        };
        let root = Path::new(env!("CARGO_MANIFEST_DIR"));
        if !case_id.starts_with(&format!("{}::", selected.catalog.php_test_class))
            || !catalog_member
        {
            return Err(failure("reviewed case/catalog index membership differs"));
        }
        let inputs = reader::load_case(
            root,
            &root.join(selected.catalog.relative_path),
            selected.catalog.sha256,
            case_id,
        )?;
        if inputs.profile.app_timezone != "UTC"
            || inputs.profile.php_default_timezone != "UTC"
            || inputs.profile.php_int_size != 8
            || inputs.profile.precision != "14"
            || inputs.profile.serialize_precision != "-1"
        {
            return Err(failure(
                "native fixture adapter supports only the reviewed UTC/PHP64 numeric profile",
            ));
        }
        Ok::<_, FixtureError>(inputs)
    })();
    match loaded {
        Ok(inputs) => Ok(FixtureCase {
            registry,
            state: Mutex::new(Session {
                inputs,
                fixture_cursor: 0,
                entropy_cursor: 0,
                inflight: false,
                violation: None,
                roundtrips: vec![],
            }),
            finished: false,
        }),
        Err(error) => {
            registry.poisoned.store(true, Ordering::SeqCst);
            registry.active.store(false, Ordering::SeqCst);
            Err(error)
        }
    }
}
impl Session {
    fn reject<T>(&mut self, message: impl Into<String>) -> Result<T, FixtureError> {
        let message = message.into();
        self.violation.get_or_insert_with(|| message.clone());
        Err(failure(message))
    }
    fn entropy(&mut self, channel: &str, min: i64, max: i64) -> Result<i64, FixtureError> {
        let Some(entry) = self.inputs.entropy.get(self.entropy_cursor) else {
            return self.reject("missing recorded entropy input");
        };
        if entry.channel != channel
            || entry.minimum != min
            || entry.maximum != max
            || entry.value < min
            || entry.value > max
        {
            return self.reject("entropy channel/order/bounds mismatch");
        }
        let value = entry.value;
        self.entropy_cursor += 1;
        Ok(value)
    }
}
impl FixtureCase {
    fn reserve(
        &self,
        kind: &str,
        quantity: Option<i64>,
        price: Option<i64>,
    ) -> Result<FixtureEntry, FixtureError> {
        let mut state = self
            .state
            .lock()
            .map_err(|_| failure("fixture state mutex poisoned"))?;
        if let Some(message) = &state.violation {
            return Err(failure(message.clone()));
        }
        if state.inflight {
            return state.reject("a native fixture operation is already in progress");
        }
        let Some(entry) = state.inputs.fixtures.get(state.fixture_cursor).cloned() else {
            return state.reject("missing recorded fixture input");
        };
        let checked = (|| {
            if entry.php_class != format!("Bavix\\Wallet\\Test\\Infra\\Models\\{kind}")
                || entry.key_name != "id"
                || entry.date_format != "Y-m-d H:i:s"
            {
                return Err(failure("fixture class/order/key/date-format mismatch"));
            }
            let user = matches!(
                kind,
                "Buyer"
                    | "UserMulti"
                    | "UserCashier"
                    | "User"
                    | "UserFloat"
                    | "UserConfirm"
                    | "UserDynamic"
            );
            if entry.logical_table
                != if user {
                    "users"
                } else if kind == "Manager" {
                    "managers"
                } else {
                    "items"
                }
            {
                return Err(failure("fixture logical table mismatch"));
            }
            if let Some(quantity) = quantity
                && integer(&entry.creating_attributes, "quantity")? != quantity
            {
                return Err(failure(
                    "explicit quantity override differs from recorded source input",
                ));
            }
            if let Some(price) = price
                && integer(&entry.creating_attributes, "price")? != price
            {
                return Err(failure(
                    "explicit price override differs from recorded source input",
                ));
            }
            Ok::<_, FixtureError>(())
        })();
        if let Err(error) = checked {
            return state.reject(error.to_string());
        }
        if !matches!(
            kind,
            "Buyer"
                | "UserMulti"
                | "UserCashier"
                | "User"
                | "UserFloat"
                | "UserConfirm"
                | "UserDynamic"
                | "Manager"
        ) {
            let entropy = if kind == "ItemDiscountTax" {
                None
            } else {
                let (pmin, pmax, qmin, qmax) = match kind {
                    "ItemDiscount" => (200, 700, 10, 100),
                    "ItemMultiPrice" => (100, 700, 10, 100),
                    _ => (1, 100, 0, 10),
                };
                Some((
                    state.entropy("factory", pmin, pmax)?,
                    state.entropy("factory", qmin, qmax)?,
                ))
            };
            let validated = (|| {
                let row_price = integer(&entry.creating_attributes, "price")?;
                let row_quantity = integer(&entry.creating_attributes, "quantity")?;
                if let Some((draw_price, draw_quantity)) = entropy {
                    if price.is_none() {
                        if kind == "ItemMultiPrice" {
                            if row_price != -1
                                || prices(&entry)?
                                    .as_ref()
                                    .and_then(|v| v.get("USD"))
                                    .and_then(serde_json::Value::as_i64)
                                    != Some(draw_price)
                            {
                                return Err(failure(
                                    "multi-price source defaults differ from replayed factory entropy",
                                ));
                            }
                        } else if row_price != draw_price {
                            return Err(failure(
                                "source price differs from replayed factory entropy",
                            ));
                        }
                    }
                    if quantity.is_none() && row_quantity != draw_quantity {
                        return Err(failure(
                            "source quantity differs from replayed factory entropy",
                        ));
                    }
                } else if (price.is_none() && row_price != 250)
                    || (quantity.is_none() && row_quantity != 90)
                {
                    return Err(failure("fixed DiscountTax defaults differ from source"));
                }
                Ok::<_, FixtureError>(())
            })();
            if let Err(error) = validated {
                return state.reject(error.to_string());
            }
        }
        state.inflight = true;
        Ok(entry)
    }
    async fn materialize<T, F, Fut>(
        &self,
        kind: &str,
        quantity: Option<i64>,
        price: Option<i64>,
        create: F,
    ) -> Result<T, FixtureError>
    where
        F: FnOnce(FixtureEntry) -> Fut,
        Fut: Future<Output = Result<T, FixtureError>>,
    {
        let entry = self.reserve(kind, quantity, price)?;
        let result = match create(entry.clone()).await {
            Ok(value) => match verify_stored(&entry).await {
                Ok(proof) => Ok((value, proof)),
                Err(error) => Err(error),
            },
            Err(error) => Err(error),
        };
        let mut state = self
            .state
            .lock()
            .map_err(|_| failure("fixture state mutex poisoned"))?;
        state.inflight = false;
        match result {
            Ok((value, proof)) => {
                state.roundtrips.push(proof);
                state.fixture_cursor += 1;
                Ok(value)
            }
            Err(error) => state.reject(error.to_string()),
        }
    }
    pub async fn buyer(&self) -> Result<Buyer, FixtureError> {
        self.materialize("Buyer", None, None, async |entry| {
            BuyerFactory::create_materialized(user_input(&entry)?).await
        })
        .await
    }
    pub async fn user_multi(&self) -> Result<super::user_multi::UserMulti, FixtureError> {
        self.materialize("UserMulti", None, None, async |entry| {
            super::user_multi::UserMultiFactory::create_materialized(user_input(&entry)?).await
        })
        .await
    }
    pub async fn user_cashier(&self) -> Result<super::user_cashier::UserCashier, FixtureError> {
        self.materialize("UserCashier", None, None, async |entry| {
            super::user_cashier::UserCashierFactory::create_materialized(user_input(&entry)?).await
        })
        .await
    }
    pub async fn user(&self) -> Result<super::users::User, FixtureError> {
        self.materialize("User", None, None, async |entry| {
            super::users::UserFactory::create_materialized(user_input(&entry)?).await
        })
        .await
    }
    pub async fn user_float(&self) -> Result<super::user_float::UserFloat, FixtureError> {
        self.materialize("UserFloat", None, None, async |entry| {
            super::user_float::UserFloatFactory::create_materialized(user_input(&entry)?).await
        })
        .await
    }
    pub async fn user_confirm(&self) -> Result<super::user_confirm::UserConfirm, FixtureError> {
        self.materialize("UserConfirm", None, None, async |entry| {
            super::user_confirm::UserConfirmFactory::create_materialized(user_input(&entry)?).await
        })
        .await
    }
    pub async fn user_dynamic(&self) -> Result<super::user_dynamic::UserDynamic, FixtureError> {
        self.materialize("UserDynamic", None, None, async |entry| {
            super::user_dynamic::UserDynamicFactory::create_materialized(user_input(&entry)?).await
        })
        .await
    }
    pub async fn manager(&self) -> Result<super::managers::Manager, FixtureError> {
        self.materialize("Manager", None, None, async |entry| {
            let expected_key = manager_public_key(&entry)?;
            let manager = super::managers::ManagerFactory::create_materialized(manager_input(&entry)?).await?;
            let driver = laravel::db::default_connection()?.driver();
            if driver == laravel::db::Driver::Sqlite {
                if manager.key() != expected_key || !matches!(manager.raw_original_id(), jwallet::records::AttributeValue::Integer(value) if value == expected_key) {
                    return Err(failure("actual SQLite Manager public ROWID differs from recorded source key"));
                }
            } else {
                // The tape's UUID/name/email are shared inputs; its recorded ROWID
                // is a SQLite outcome, not an expected key on another driver.
                let stored = super::managers::ManagerRecord::find(manager.record.id.clone())
                    .await?
                    .ok_or_else(|| failure("actual Manager UUID SQL row is missing"))?;
                if stored.id != manager.record.id {
                    return Err(failure("actual Manager UUID SQL readback differs"));
                }
                let correct = match driver {
                    laravel::db::Driver::Postgres => {
                        manager.key() == super::managers::uuid_integer_key(&stored.id)
                            && matches!(manager.raw_original_id(), jwallet::records::AttributeValue::Text(value) if value == stored.id)
                    }
                    laravel::db::Driver::MySql | laravel::db::Driver::MariaDb => {
                        manager.key() == 0
                            && matches!(manager.raw_original_id(), jwallet::records::AttributeValue::Integer(0))
                    }
                    _ => false,
                };
                if !correct {
                    return Err(failure("actual Manager creation projection differs from characterized driver"));
                }
            }
            Ok(manager)
        }).await
    }
    pub async fn item(
        &self,
        quantity: Option<i64>,
        price: Option<i64>,
    ) -> Result<Item, FixtureError> {
        self.materialize("Item", quantity, price, async |entry| {
            Ok(ItemFactory::create_materialized(item_input(&entry)?).await?)
        })
        .await
    }
    pub async fn item_meta(
        &self,
        quantity: Option<i64>,
        price: Option<i64>,
    ) -> Result<ItemMeta, FixtureError> {
        self.materialize("ItemMeta", quantity, price, async |entry| {
            Ok(ItemMetaFactory::create_materialized(item_input(&entry)?).await?)
        })
        .await
    }
    pub fn test_random(&self, min: i64, max: i64) -> Result<i64, FixtureError> {
        let mut state = self
            .state
            .lock()
            .map_err(|_| failure("fixture state mutex poisoned"))?;
        if let Some(message) = &state.violation {
            return Err(failure(message.clone()));
        }
        if state.inflight {
            return state.reject("test entropy requested during native fixture creation");
        }
        state.entropy("test", min, max)
    }
    pub fn roundtrip_evidence(&self) -> Result<Vec<RoundTripEvidence>, FixtureError> {
        Ok(self
            .state
            .lock()
            .map_err(|_| failure("fixture state mutex poisoned"))?
            .roundtrips
            .clone())
    }
    pub fn finish(mut self) -> Result<(), FixtureError> {
        let state = self
            .state
            .lock()
            .map_err(|_| failure("fixture state mutex poisoned"))?;
        let valid = state.violation.is_none()
            && !state.inflight
            && state.fixture_cursor == state.inputs.fixtures.len()
            && state.entropy_cursor == state.inputs.entropy.len()
            && !self.registry.poisoned.load(Ordering::SeqCst);
        if !valid {
            return Err(failure(format!(
                "fixture inputs unfinished or violated: fixtures {}/{}, entropy {}/{}, violation {:?}",
                state.fixture_cursor,
                state.inputs.fixtures.len(),
                state.entropy_cursor,
                state.inputs.entropy.len(),
                state.violation
            )));
        }
        self.finished = true;
        self.registry.active.store(false, Ordering::SeqCst);
        Ok(())
    }
}
macro_rules! product_method {
    ($method:ident,$kind:literal,$model:ident,$factory:ident) => {
        impl FixtureCase {
            pub async fn $method(
                &self,
                quantity: Option<i64>,
                price: Option<i64>,
            ) -> Result<super::item_policies::$model, FixtureError> {
                self.materialize($kind, quantity, price, async |entry| {
                    Ok(
                        super::item_policies::$factory::create_materialized(item_input(&entry)?)
                            .await?,
                    )
                })
                .await
            }
        }
    };
}
product_method!(
    item_discount,
    "ItemDiscount",
    ItemDiscount,
    ItemDiscountFactory
);
product_method!(item_tax, "ItemTax", ItemTax, ItemTaxFactory);
product_method!(
    item_discount_tax,
    "ItemDiscountTax",
    ItemDiscountTax,
    ItemDiscountTaxFactory
);
product_method!(item_min_tax, "ItemMinTax", ItemMinTax, ItemMinTaxFactory);
product_method!(item_max_tax, "ItemMaxTax", ItemMaxTax, ItemMaxTaxFactory);
product_method!(
    item_merchant_fee_deductible,
    "ItemMerchantFeeDeductible",
    ItemMerchantFeeDeductible,
    ItemMerchantFeeDeductibleFactory
);
impl FixtureCase {
    pub async fn item_wallet(
        &self,
        quantity: Option<i64>,
        price: Option<i64>,
    ) -> Result<super::items::ItemWallet, FixtureError> {
        self.materialize("ItemWallet", quantity, price, async |entry| {
            Ok(
                super::item_policies::ItemWalletFactory::create_materialized(item_input(&entry)?)
                    .await?,
            )
        })
        .await
    }
    pub async fn item_multi_price(
        &self,
        quantity: Option<i64>,
        price: Option<i64>,
    ) -> Result<super::items::ItemMultiPrice, FixtureError> {
        self.materialize("ItemMultiPrice", quantity, price, async |entry| {
            Ok(
                super::item_policies::ItemMultiPriceFactory::create_materialized(item_input(
                    &entry,
                )?)
                .await?,
            )
        })
        .await
    }
}
impl Drop for FixtureCase {
    fn drop(&mut self) {
        if !self.finished {
            self.registry.poisoned.store(true, Ordering::SeqCst);
            self.registry.active.store(false, Ordering::SeqCst);
        }
    }
}
fn attribute<'a>(values: &'a [RawAttribute], name: &str) -> Result<&'a RawValue, FixtureError> {
    values
        .iter()
        .find(|a| a.name == name)
        .map(|a| &a.value)
        .ok_or_else(|| failure(format!("missing raw input attribute {name}")))
}
fn integer(values: &[RawAttribute], name: &str) -> Result<i64, FixtureError> {
    match attribute(values, name)? {
        RawValue::Integer(value) => Ok(value.parse()?),
        _ => Err(failure(format!("native integer input required for {name}"))),
    }
}
fn text(values: &[RawAttribute], name: &str) -> Result<String, FixtureError> {
    match attribute(values, name)? {
        RawValue::Text(value) => Ok(value.clone()),
        _ => Err(failure(format!("native string input required for {name}"))),
    }
}
fn key(entry: &FixtureEntry) -> Result<u64, FixtureError> {
    let id = integer(&entry.stored_row, "id")?;
    if entry.public_key != RawValue::Integer(id.to_string()) {
        return Err(failure("public fixture key differs from stored key"));
    }
    Ok(u64::try_from(id)?)
}
fn timestamp(
    values: &[RawAttribute],
    name: &str,
) -> Result<Option<laravel::time::Timestamp>, FixtureError> {
    match attribute(values, name)? {
        RawValue::Null => Ok(None),
        RawValue::Text(value) if value.len() == 19 && value.as_bytes()[10] == b' ' => {
            Ok(Some(format!("{}Z", value.replace(' ', "T")).parse()?))
        }
        _ => Err(failure(
            "unsupported source SQL datetime spelling for reviewed UTC profile",
        )),
    }
}
fn prices(entry: &FixtureEntry) -> Result<Option<serde_json::Value>, FixtureError> {
    match attribute(&entry.stored_row, "prices")? {
        RawValue::Null => Ok(None),
        RawValue::Text(value) => Ok(Some(serde_json::from_str(value)?)),
        _ => Err(failure("source stored prices must be nullable JSON text")),
    }
}
fn user_input(entry: &FixtureEntry) -> Result<MaterializedUserFixture, FixtureError> {
    Ok(MaterializedUserFixture {
        id: key(entry)?,
        name: text(&entry.stored_row, "name")?,
        email: text(&entry.stored_row, "email")?,
        created_at: timestamp(&entry.stored_row, "created_at")?,
        updated_at: timestamp(&entry.stored_row, "updated_at")?,
    })
}
fn manager_public_key(entry: &FixtureEntry) -> Result<i64, FixtureError> {
    match &entry.public_key {
        RawValue::Integer(value)
            if integer(&entry.created_attributes, "id")? == value.parse::<i64>()? =>
        {
            Ok(value.parse()?)
        }
        _ => Err(failure(
            "recorded Manager public/created key must be the same PHP integer ROWID",
        )),
    }
}
fn manager_input(
    entry: &FixtureEntry,
) -> Result<super::managers::MaterializedManagerFixture, FixtureError> {
    let stored_uuid = text(&entry.stored_row, "id")?;
    if stored_uuid != text(&entry.creating_attributes, "id")? {
        return Err(failure(
            "Manager actual stored UUID differs from creating UUID",
        ));
    }
    Ok(super::managers::MaterializedManagerFixture {
        stored_uuid,
        name: text(&entry.stored_row, "name")?,
        email: text(&entry.stored_row, "email")?,
        created_at: timestamp(&entry.stored_row, "created_at")?,
        updated_at: timestamp(&entry.stored_row, "updated_at")?,
    })
}
fn item_input(entry: &FixtureEntry) -> Result<MaterializedItemFixture, FixtureError> {
    Ok(MaterializedItemFixture {
        id: key(entry)?,
        name: text(&entry.stored_row, "name")?,
        price: integer(&entry.stored_row, "price")?,
        prices: prices(entry)?,
        quantity: integer(&entry.stored_row, "quantity")?,
        created_at: timestamp(&entry.stored_row, "created_at")?,
        updated_at: timestamp(&entry.stored_row, "updated_at")?,
    })
}

struct RawRoundTrip(Vec<RawAttribute>);
impl laravel::db::FromRow for RawRoundTrip {
    fn from_row(row: &laravel::db::AnyRow) -> laravel::Result<Self> {
        if !row
            .column_names()
            .iter()
            .any(|name| name.starts_with("jwallet_type_"))
        {
            return native_roundtrip(row);
        }
        let mut attributes = vec![];
        for name in row
            .column_names()
            .into_iter()
            .filter(|name| !name.starts_with("jwallet_type_"))
        {
            let alias = format!("jwallet_type_{name}");
            let kind: String = row.try_get(alias.as_str())?;
            let value = match kind.as_str() {
                "null" => RawValue::Null,
                "integer" => RawValue::Integer(row.try_get::<i64>(name)?.to_string()),
                "real" => {
                    let value: f64 = row.try_get(name)?;
                    if !value.is_finite() {
                        return Err(laravel::Error::msg("nonfinite raw fixture cell"));
                    }
                    RawValue::Float64Bits(value.to_bits())
                }
                "text" => RawValue::Text(row.try_get(name)?),
                _ => return Err(laravel::Error::msg("unsupported raw fixture cell type")),
            };
            attributes.push(RawAttribute {
                name: name.to_owned(),
                value,
            });
        }
        Ok(Self(attributes))
    }
}
#[cfg(any(feature = "postgres", feature = "mysql"))]
fn native_roundtrip(row: &laravel::db::AnyRow) -> laravel::Result<RawRoundTrip> {
    use laravel::db::{
        self,
        sqlx::{Row, TypeInfo, ValueRef},
    };
    let mut attributes = Vec::with_capacity(row.len());
    for (index, name) in row.column_names().into_iter().enumerate() {
        let (is_null, kind) = match row {
            #[cfg(feature = "postgres")]
            db::AnyRow::Postgres(row) => {
                let value = row.try_get_raw(index)?;
                (value.is_null(), value.type_info().name().to_owned())
            }
            #[cfg(feature = "mysql")]
            db::AnyRow::MySql(row) => {
                let value = row.try_get_raw(index)?;
                (value.is_null(), value.type_info().name().to_owned())
            }
            _ => {
                return Err(laravel::Error::msg(
                    "Native fixture decoder requires PostgreSQL or MySQL/MariaDB",
                ));
            }
        };
        let value = if is_null {
            RawValue::Null
        } else {
            match kind.to_ascii_uppercase().as_str() {
                "INT2" | "INT4" | "INT8" | "INT" | "INTEGER" | "SMALLINT" | "TINYINT"
                | "MEDIUMINT" | "BIGINT" => {
                    RawValue::Integer(row.try_get::<i64>(index)?.to_string())
                }
                kind if kind.contains("UNSIGNED") => {
                    RawValue::Integer(row.try_get::<u64>(index)?.to_string())
                }
                "TEXT" | "VARCHAR" | "NVARCHAR" | "CHAR" | "BPCHAR" | "STRING" | "CLOB"
                | "UUID" => RawValue::Text(row.try_get(index)?),
                "JSON" | "JSONB" => RawValue::Text(serde_json::to_string(
                    &row.try_get::<serde_json::Value>(index)?,
                )?),
                // MariaDB exposes its JSON alias as binary text in SQLx metadata.
                // Accept only the actual prices JSON column, preserving the SQL
                // bytes through UTF-8/JSON validation before the tape comparison.
                "BLOB" if name == "prices" => {
                    let bytes: Vec<u8> = row.try_get(index)?;
                    let text = String::from_utf8(bytes).map_err(laravel::Error::from)?;
                    let _: serde_json::Value = serde_json::from_str(&text)?;
                    RawValue::Text(text)
                }
                "TIMESTAMP" | "TIMESTAMPTZ" | "DATETIME" => {
                    RawValue::Text(row.try_get::<laravel::time::Timestamp>(index)?.to_string())
                }
                "FLOAT" | "FLOAT4" | "FLOAT8" | "DOUBLE" | "DOUBLE PRECISION" | "REAL" => {
                    let value = row.try_get::<f64>(index)?;
                    if !value.is_finite() {
                        return Err(laravel::Error::msg("Nonfinite native fixture cell"));
                    }
                    RawValue::Float64Bits(value.to_bits())
                }
                "BOOL" | "BOOLEAN" => RawValue::Bool(row.try_get(index)?),
                _ => {
                    return Err(laravel::Error::msg(format!(
                        "Unsupported native fixture SQL type: {kind}"
                    )));
                }
            }
        };
        attributes.push(RawAttribute {
            name: name.into(),
            value,
        });
    }
    Ok(RawRoundTrip(attributes))
}
#[cfg(not(any(feature = "postgres", feature = "mysql")))]
fn native_roundtrip(_row: &laravel::db::AnyRow) -> laravel::Result<RawRoundTrip> {
    Err(laravel::Error::msg(
        "Native fixture driver feature is not enabled",
    ))
}

fn same_prices(expected: &RawValue, actual: &RawValue) -> Result<bool, FixtureError> {
    match (expected, actual) {
        (RawValue::Null, RawValue::Null) => Ok(true),
        (RawValue::Text(expected), RawValue::Text(actual)) => {
            Ok(serde_json::from_str::<serde_json::Value>(expected)?
                == serde_json::from_str::<serde_json::Value>(actual)?)
        }
        _ => Ok(false),
    }
}

fn same_datetime(expected: &RawValue, actual: &RawValue) -> Result<bool, FixtureError> {
    match (expected, actual) {
        (RawValue::Null, RawValue::Null) => Ok(true),
        (RawValue::Text(source), RawValue::Text(native)) => {
            if source.len() != 19 || source.as_bytes()[10] != b' ' {
                return Err(failure("source fixture datetime precision/format changed"));
            }
            let source: laravel::time::Timestamp =
                format!("{}Z", source.replace(' ', "T")).parse()?;
            let native = if native.len() == 19 && native.as_bytes()[10] == b' ' {
                format!("{}Z", native.replace(' ', "T"))
            } else if (native.len() == 20 && native.ends_with('Z')
                || native.len() == 25 && native.ends_with("+00:00"))
                && native.as_bytes()[10] == b'T'
            {
                native.clone()
            } else {
                return Err(failure(
                    "native fixture datetime has extra fraction/non-UTC/unsupported spelling",
                ));
            };
            Ok(source == native.parse::<laravel::time::Timestamp>()?)
        }
        _ => Ok(false),
    }
}
async fn verify_stored(entry: &FixtureEntry) -> Result<RoundTripEvidence, FixtureError> {
    let sqlite = laravel::db::default_connection()?.driver() == laravel::db::Driver::Sqlite;
    let query = laravel::db::table(format!("tests{}", entry.logical_table));
    let query = if entry.logical_table == "managers" {
        query.filter(laravel::db::col("id").eq(text(&entry.stored_row, "id")?))
    } else {
        query.filter(laravel::db::col("id").eq(i64::try_from(key(entry)?)?))
    };
    let actual = if !sqlite {
        let columns = if matches!(entry.logical_table.as_str(), "users" | "managers") {
            vec!["id", "name", "email", "created_at", "updated_at"]
        } else {
            vec![
                "id",
                "name",
                "price",
                "prices",
                "quantity",
                "created_at",
                "updated_at",
            ]
        };
        query.select(columns).first::<RawRoundTrip>().await?
    } else if matches!(entry.logical_table.as_str(), "users" | "managers") {
        query
            .select((
                "id",
                "name",
                "email",
                "created_at",
                "updated_at",
                laravel::db::raw!("typeof(id)").alias("jwallet_type_id"),
                laravel::db::raw!("typeof(name)").alias("jwallet_type_name"),
                laravel::db::raw!("typeof(email)").alias("jwallet_type_email"),
                laravel::db::raw!("typeof(created_at)").alias("jwallet_type_created_at"),
                laravel::db::raw!("typeof(updated_at)").alias("jwallet_type_updated_at"),
            ))
            .first::<RawRoundTrip>()
            .await?
    } else {
        query
            .select([
                "id",
                "name",
                "price",
                "prices",
                "quantity",
                "created_at",
                "updated_at",
            ])
            .add_select((
                laravel::db::raw!("typeof(id)").alias("jwallet_type_id"),
                laravel::db::raw!("typeof(name)").alias("jwallet_type_name"),
                laravel::db::raw!("typeof(price)").alias("jwallet_type_price"),
                laravel::db::raw!("typeof(prices)").alias("jwallet_type_prices"),
                laravel::db::raw!("typeof(quantity)").alias("jwallet_type_quantity"),
                laravel::db::raw!("typeof(created_at)").alias("jwallet_type_created_at"),
                laravel::db::raw!("typeof(updated_at)").alias("jwallet_type_updated_at"),
            ))
            .first::<RawRoundTrip>()
            .await?
    }
    .ok_or_else(|| failure("materialized native fixture row is absent"))?
    .0;
    if actual.len() != entry.stored_row.len() {
        return Err(failure("materialized row field set differs"));
    }
    for (native, source) in actual.iter().zip(&entry.stored_row) {
        if native.name != source.name {
            return Err(failure("materialized row column order differs"));
        }
        let equal = if matches!(native.name.as_str(), "created_at" | "updated_at") {
            same_datetime(&source.value, &native.value)?
        } else if !sqlite && native.name == "prices" {
            same_prices(&source.value, &native.value)?
        } else {
            source.value == native.value
        };
        if !equal {
            return Err(failure(format!(
                "materialized row value/type differs for {}",
                native.name
            )));
        }
    }
    Ok(RoundTripEvidence {
        php_class: entry.php_class.clone(),
        native_stored_row: actual,
        datetime_mapping: if sqlite {
            "generated host timestamps only: actual TEXT, UTC instant, zero fractional seconds; raw strings retained"
        } else {
            "actual native SQL date/time cells decoded by SDK to UTC instants; zero fractions required; JSON prices decoded from actual SQL cells; native mapped values retained"
        },
    })
}

#[cfg(test)]
mod checks {
    #[test]
    fn native_json_mapping_preserves_values_types_and_null_identity() {
        use super::*;
        let expected = RawValue::Text("{\"USD\":\"0001.25\",\"count\":1}".into());
        assert!(
            same_prices(
                &expected,
                &RawValue::Text("{ \"count\":1,\"USD\":\"0001.25\" }".into())
            )
            .unwrap()
        );
        assert!(
            !same_prices(
                &expected,
                &RawValue::Text("{\"USD\":\"1.25\",\"count\":1}".into())
            )
            .unwrap()
        );
        assert!(!same_prices(&RawValue::Null, &RawValue::Text("null".into())).unwrap());
        assert!(!same_prices(&RawValue::Text("true".into()), &RawValue::Text("1".into())).unwrap());
        assert!(same_prices(&expected, &RawValue::Text("invalid-json".into())).is_err());
    }

    use super::*;
    #[laravel::test(app=crate::support::create_app)]
    async fn candidate_manager_rejects_forged_public_key_after_real_insert(
        _app: laravel::Application,
    ) {
        let fixtures = begin_indexed_case(
            "Bavix\\Wallet\\Test\\Units\\Domain\\ModelTableTest::test_transfer_table_name",
            true,
        )
        .await
        .unwrap();
        fixtures.user().await.unwrap();
        fixtures.user().await.unwrap();
        {
            let mut state = fixtures.state.lock().unwrap();
            let entry = &mut state.inputs.fixtures[2];
            entry.public_key = RawValue::Integer("2".into());
            entry
                .created_attributes
                .iter_mut()
                .find(|a| a.name == "id")
                .unwrap()
                .value = RawValue::Integer("2".into());
        }
        let error = fixtures
            .manager()
            .await
            .err()
            .expect("actual native ROWID must not be overwritten by expected key");
        assert!(
            error
                .to_string()
                .contains("actual SQLite Manager public ROWID differs")
        );
        assert_eq!(
            super::super::managers::ManagerRecord::query()
                .count()
                .await
                .unwrap(),
            1
        );
        assert!(fixtures.finish().is_err());
    }
    #[laravel::test(app=crate::support::create_app)]
    async fn public_adopted_membership_is_explicit_and_rejects_foreign_case(
        _app: laravel::Application,
    ) {
        assert_eq!(reader::adopted_cases().count(), 232);
        let fixtures = begin_case(
            "Bavix\\Wallet\\Test\\Units\\Domain\\WalletTest::test_get_dynamic_default_slug",
        )
        .await
        .unwrap();
        fixtures.user_dynamic().await.unwrap();
        fixtures.finish().unwrap();
        assert!(
            begin_case("Bavix\\Wallet\\Test\\Units\\Service\\MathTest::test_abs")
                .await
                .is_err()
        );
    }
    #[laravel::test(app=crate::support::create_app)]
    async fn candidate133_inputs_roundtrip162_actual_native_rows(_app: laravel::Application) {
        use std::collections::BTreeMap;
        let mut rows = 0usize;
        let mut kinds = BTreeMap::<String, usize>::new();
        let mut actual_observations = vec![];
        for candidate in reader::CAPTURED_CASES {
            laravel::db::query!("DROP TABLE IF EXISTS testsusers")
                .statement()
                .await
                .unwrap();
            laravel::db::query!("DROP TABLE IF EXISTS testsmanagers")
                .statement()
                .await
                .unwrap();
            laravel::db::query!("DROP TABLE IF EXISTS testsitems")
                .statement()
                .await
                .unwrap();
            let fixtures = begin_case(candidate.case_id).await.unwrap();
            assert!(fixtures.state.lock().unwrap().inputs.entropy.is_empty());
            loop {
                let next = {
                    let state = fixtures.state.lock().unwrap();
                    state
                        .inputs
                        .fixtures
                        .get(state.fixture_cursor)
                        .map(|entry| entry.php_class.rsplit('\\').next().unwrap().to_owned())
                };
                let Some(kind) = next else {
                    break;
                };
                match kind.as_str() {
                    "Buyer" => {
                        fixtures.buyer().await.unwrap();
                    }
                    "User" => {
                        fixtures.user().await.unwrap();
                    }
                    "UserFloat" => {
                        fixtures.user_float().await.unwrap();
                    }
                    "UserConfirm" => {
                        fixtures.user_confirm().await.unwrap();
                    }
                    "UserDynamic" => {
                        fixtures.user_dynamic().await.unwrap();
                    }
                    "Manager" => {
                        fixtures.manager().await.unwrap();
                    }
                    "UserMulti" => {
                        fixtures.user_multi().await.unwrap();
                    }
                    _ => panic!("unhandled actual captured fixture kind {kind}"),
                }
            }
            let proof = fixtures.roundtrip_evidence().unwrap();
            rows += proof.len();
            actual_observations.push(serde_json::json!({
                "case_id": candidate.case_id,
                "native_rows": proof.iter().map(|row|serde_json::json!({
                    "php_class": row.php_class,
                    "datetime_mapping": row.datetime_mapping,
                    "stored_row": row.native_stored_row.iter().map(|attribute|serde_json::json!({
                        "name": attribute.name,
                        "value": match &attribute.value {
                            RawValue::Null => serde_json::json!({"type":"null"}),
                            RawValue::Bool(value) => serde_json::json!({"type":"bool","value":value}),
                            RawValue::Integer(value) => serde_json::json!({"type":"int","value":value}),
                            RawValue::Text(value) => serde_json::json!({"type":"string","value":value}),
                            RawValue::Float64Bits(value) => serde_json::json!({"type":"float64_bits","value":format!("{value:016x}")}),
                        }
                    })).collect::<Vec<_>>()
                })).collect::<Vec<_>>()
            }));
            for row in proof {
                *kinds
                    .entry(row.php_class.rsplit('\\').next().unwrap().to_owned())
                    .or_default() += 1;
            }
            fixtures.finish().unwrap();
        }
        assert_eq!(reader::CAPTURED_CASES.len(), 133);
        assert_eq!(rows, 162);
        assert_eq!(
            kinds,
            BTreeMap::from([
                ("Buyer".into(), 85),
                ("User".into(), 43),
                ("UserFloat".into(), 17),
                ("UserMulti".into(), 12),
                ("UserConfirm".into(), 3),
                ("Manager".into(), 1),
                ("UserDynamic".into(), 1)
            ])
        );
        if let Some(path) = std::env::var_os("JWALLET_NATIVE_FIXTURE_CORPUS_PATH") {
            use std::io::Write;
            let mut output = std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(path)
                .unwrap();
            output.write_all(serde_json::to_string_pretty(&serde_json::json!({
                "schema":"jwallet-native-input-corpus-observations-v1",
                "case_count":133,"native_row_count":162,"cases":actual_observations,
                "scope":"Input-only real native SQL rows; normalized generated-host UTC dates only; no wallet behavior or primary adoption"
            })).unwrap().as_bytes()).unwrap();
        }
        println!(
            "candidate input-only native roundtrip:133 scenarios,162 actual rows,{kinds:?};0 wallet observations; no primary adoption"
        );
    }
    #[laravel::test(app=crate::support::create_app)]
    async fn candidate_manager_keeps_actual_uuid_row_and_observed_public_rowid(
        _app: laravel::Application,
    ) {
        use jwallet::{models::WalletOwner, records::AttributeValue, state::WalletKey};
        let fixtures = begin_indexed_case(
            "Bavix\\Wallet\\Test\\Units\\Domain\\ModelTableTest::test_transfer_table_name",
            true,
        )
        .await
        .unwrap();
        fixtures.user().await.unwrap();
        fixtures.user().await.unwrap();
        let expected = fixtures.state.lock().unwrap().inputs.fixtures[2].clone();
        let manager = fixtures.manager().await.unwrap();
        let public = match expected.public_key {
            RawValue::Integer(ref value) => value.parse::<i64>().unwrap(),
            _ => panic!("actual PHP public Manager key must be integer"),
        };
        assert_eq!(manager.key(), public);
        assert_eq!(manager.record.id, text(&expected.stored_row, "id").unwrap());
        assert_eq!(manager.holder_ref().key, Some(WalletKey::Integer(public)));
        assert!(
            matches!(manager.raw_original_id(), AttributeValue::Integer(value) if value==public)
        );
        assert!(
            super::super::managers::Manager::find(public)
                .await
                .unwrap()
                .is_none()
        );
        assert_eq!(fixtures.roundtrip_evidence().unwrap().len(), 3);
        fixtures.finish().unwrap();
    }
    #[laravel::test(app=crate::support::create_app)]
    async fn candidate_user_confirm_uses_actual_materialized_row(_app: laravel::Application) {
        let fixtures = begin_indexed_case(
            "Bavix\\Wallet\\Test\\Units\\Domain\\ConfirmTest::test_confirm_without_wallet",
            true,
        )
        .await
        .unwrap();
        let expected = fixtures.state.lock().unwrap().inputs.fixtures[0].clone();
        let user = fixtures.user_confirm().await.unwrap();
        assert_eq!(user.record.id, key(&expected).unwrap());
        assert_eq!(fixtures.roundtrip_evidence().unwrap().len(), 1);
        fixtures.finish().unwrap();
    }
    #[laravel::test(app=crate::support::create_app)]
    async fn candidate_user_uses_actual_materialized_row(_app: laravel::Application) {
        let fixtures = begin_indexed_case("Bavix\\Wallet\\Test\\Units\\Domain\\ConfirmTest::test_transaction_reset_confirm_success", true).await.unwrap();
        let expected = fixtures.state.lock().unwrap().inputs.fixtures[0].clone();
        let user = fixtures.user().await.unwrap();
        assert_eq!(user.record.id, key(&expected).unwrap());
        assert_eq!(fixtures.roundtrip_evidence().unwrap().len(), 1);
        let second = fixtures.state.lock().unwrap().inputs.fixtures[1].clone();
        assert_eq!(
            fixtures.user().await.unwrap().record.id,
            key(&second).unwrap()
        );
        fixtures.finish().unwrap();
    }
    #[laravel::test(app=crate::support::create_app)]
    async fn candidate_user_float_uses_actual_materialized_row(_app: laravel::Application) {
        let fixtures = begin_indexed_case(
            "Bavix\\Wallet\\Test\\Units\\Domain\\WalletFloatTest::test_balance_is_empty",
            true,
        )
        .await
        .unwrap();
        let expected = fixtures.state.lock().unwrap().inputs.fixtures[0].clone();
        let user = fixtures.user_float().await.unwrap();
        assert_eq!(user.record.id, key(&expected).unwrap());
        assert_eq!(fixtures.roundtrip_evidence().unwrap().len(), 1);
        fixtures.finish().unwrap();
    }
    #[laravel::test(app=crate::support::create_app)]
    async fn candidate_user_dynamic_uses_actual_materialized_row(_app: laravel::Application) {
        let fixtures = begin_indexed_case(
            "Bavix\\Wallet\\Test\\Units\\Domain\\WalletTest::test_get_dynamic_default_slug",
            true,
        )
        .await
        .unwrap();
        let expected = fixtures.state.lock().unwrap().inputs.fixtures[0].clone();
        let user = fixtures.user_dynamic().await.unwrap();
        assert_eq!(user.record.id, key(&expected).unwrap());
        use jwallet::models::WalletOwner;
        let email = text(&expected.stored_row, "email").unwrap();
        assert_eq!(user.record.email, email);
        assert_eq!(
            user.dynamic_default_slug(),
            Some(format!("default-{email}"))
        );
        assert_eq!(fixtures.roundtrip_evidence().unwrap().len(), 1);
        fixtures.finish().unwrap();
    }
    #[laravel::test(app=crate::support::create_app)]
    async fn sealed_original_pay_inputs_create_real_native_rows(_app: laravel::Application) {
        let fixtures = begin_case("Bavix\\Wallet\\Test\\Units\\Domain\\ProductTest::test_pay")
            .await
            .unwrap();
        let buyer = fixtures.buyer().await.unwrap();
        let item = fixtures.item(Some(1), None).await.unwrap();
        assert_eq!(buyer.key(), 1);
        assert_eq!(item.record.as_ref().unwrap().id, 1);
        assert_eq!(item.record.as_ref().unwrap().quantity, 1);
        assert_eq!(
            super::super::buyers::BuyerRecord::query()
                .count()
                .await
                .unwrap(),
            1
        );
        assert_eq!(
            super::super::items::ItemRecord::query()
                .count()
                .await
                .unwrap(),
            1
        );
        let proofs = fixtures.roundtrip_evidence().unwrap();
        assert_eq!(proofs.len(), 2);
        assert_eq!(
            proofs[0].php_class,
            "Bavix\\Wallet\\Test\\Infra\\Models\\Buyer"
        );
        assert!(proofs.iter().all(|proof| {
            proof.native_stored_row.iter().any(|attribute| {
                attribute.name == "created_at" && matches!(attribute.value, RawValue::Text(_))
            })
        }));
        assert!(
            proofs
                .iter()
                .all(|p| p.datetime_mapping.contains("raw strings retained"))
        );
        println!("native fixture roundtrips: {proofs:?}");
        fixtures.finish().unwrap();
    }
    #[test]
    fn generated_host_datetime_normalization_is_narrow_and_preserves_instant() {
        let source = RawValue::Text("2010-01-28 13:00:00".into());
        assert!(
            same_datetime(&source, &RawValue::Text("2010-01-28T13:00:00+00:00".into())).unwrap()
        );
        assert!(!same_datetime(&source, &RawValue::Text("2010-01-28T13:00:01Z".into())).unwrap());
        assert!(
            same_datetime(&source, &RawValue::Text("2010-01-28T13:00:00.000Z".into())).is_err()
        );
        assert!(!same_datetime(&source, &RawValue::Integer("1264683600".into())).unwrap());
    }
    #[laravel::test(app=crate::support::create_app)]
    async fn explicit_override_violation_cannot_be_retried_or_hidden_by_finish(
        _app: laravel::Application,
    ) {
        let fixtures = begin_case("Bavix\\Wallet\\Test\\Units\\Domain\\ProductTest::test_pay")
            .await
            .unwrap();
        fixtures.buyer().await.unwrap();
        assert!(fixtures.item(Some(2), None).await.is_err());
        assert!(fixtures.item(Some(1), None).await.is_err());
        assert!(fixtures.finish().is_err());
        assert!(
            begin_case("Bavix\\Wallet\\Test\\Units\\Domain\\ProductTest::test_pay")
                .await
                .is_err()
        );
    }
    #[laravel::test(app=crate::support::create_app)]
    async fn finish_rejects_missing_inputs_and_abandoned_guard_poison_is_app_scoped(
        _app: laravel::Application,
    ) {
        let fixtures = begin_case("Bavix\\Wallet\\Test\\Units\\Domain\\ProductTest::test_pay")
            .await
            .unwrap();
        assert!(fixtures.finish().is_err());
        assert!(
            begin_case("Bavix\\Wallet\\Test\\Units\\Domain\\ProductTest::test_pay")
                .await
                .is_err()
        );
    }
    #[laravel::test(app=crate::support::create_app)]
    async fn raw_roundtrip_rejects_changed_fields_and_non_text_timestamp(
        _app: laravel::Application,
    ) {
        let fixtures = begin_case("Bavix\\Wallet\\Test\\Units\\Domain\\ProductTest::test_pay")
            .await
            .unwrap();
        fixtures.buyer().await.unwrap();
        fixtures.item(Some(1), None).await.unwrap();
        let entry = fixtures.state.lock().unwrap().inputs.fixtures[1].clone();
        laravel::db::query!("UPDATE testsitems SET prices='changed-raw-json' WHERE id=1")
            .statement()
            .await
            .unwrap();
        assert!(verify_stored(&entry).await.is_err());
        laravel::db::query!("UPDATE testsitems SET prices=NULL,created_at=X'31' WHERE id=1")
            .statement()
            .await
            .unwrap();
        assert!(verify_stored(&entry).await.is_err());
        fixtures.finish().unwrap();
    }
    #[laravel::test(app=crate::support::create_app)]
    async fn every_reviewed_input_row_roundtrips_with_all_raw_fields_checked(
        _app: laravel::Application,
    ) {
        let mut rows = 0usize;
        for reviewed in reader::REVIEWED_CASES {
            // Input-only proof: each source case gets a fresh host table set. No wallet table/state is touched.
            laravel::db::query!("DROP TABLE IF EXISTS testsusers")
                .statement()
                .await
                .unwrap();
            laravel::db::query!("DROP TABLE IF EXISTS testsitems")
                .statement()
                .await
                .unwrap();
            let fixtures = begin_case(reviewed.case_id).await.unwrap();
            loop {
                let next = {
                    let state = fixtures.state.lock().unwrap();
                    if let Some(entropy) = state
                        .inputs
                        .entropy
                        .get(state.entropy_cursor)
                        .filter(|entry| entry.channel == "test")
                    {
                        Some((
                            String::new(),
                            0,
                            0,
                            Some((entropy.minimum, entropy.maximum)),
                        ))
                    } else {
                        state
                            .inputs
                            .fixtures
                            .get(state.fixture_cursor)
                            .map(|entry| {
                                (
                                    entry.php_class.rsplit('\\').next().unwrap().to_owned(),
                                    integer(&entry.creating_attributes, "quantity").unwrap_or(0),
                                    integer(&entry.creating_attributes, "price").unwrap_or(0),
                                    None,
                                )
                            })
                    }
                };
                let Some((kind, quantity, price, entropy)) = next else {
                    break;
                };
                if let Some((min, max)) = entropy {
                    fixtures.test_random(min, max).unwrap();
                    continue;
                }
                // Explicit captured scalar inputs here verify materialization, not original test override declarations.
                match kind.as_str() {
                    "Buyer" => {
                        fixtures.buyer().await.unwrap();
                    }
                    "UserMulti" => {
                        fixtures.user_multi().await.unwrap();
                    }
                    "UserCashier" => {
                        fixtures.user_cashier().await.unwrap();
                    }
                    "Item" => {
                        fixtures.item(Some(quantity), Some(price)).await.unwrap();
                    }
                    "ItemMeta" => {
                        fixtures
                            .item_meta(Some(quantity), Some(price))
                            .await
                            .unwrap();
                    }
                    "ItemWallet" => {
                        fixtures
                            .item_wallet(Some(quantity), Some(price))
                            .await
                            .unwrap();
                    }
                    "ItemMultiPrice" => {
                        fixtures
                            .item_multi_price(Some(quantity), Some(price))
                            .await
                            .unwrap();
                    }
                    "ItemDiscount" => {
                        fixtures
                            .item_discount(Some(quantity), Some(price))
                            .await
                            .unwrap();
                    }
                    "ItemTax" => {
                        fixtures
                            .item_tax(Some(quantity), Some(price))
                            .await
                            .unwrap();
                    }
                    "ItemDiscountTax" => {
                        fixtures
                            .item_discount_tax(Some(quantity), Some(price))
                            .await
                            .unwrap();
                    }
                    "ItemMinTax" => {
                        fixtures
                            .item_min_tax(Some(quantity), Some(price))
                            .await
                            .unwrap();
                    }
                    "ItemMaxTax" => {
                        fixtures
                            .item_max_tax(Some(quantity), Some(price))
                            .await
                            .unwrap();
                    }
                    "ItemMerchantFeeDeductible" => {
                        fixtures
                            .item_merchant_fee_deductible(Some(quantity), Some(price))
                            .await
                            .unwrap();
                    }
                    _ => panic!("unhandled concrete source fixture kind {kind}"),
                }
            }
            rows += fixtures.roundtrip_evidence().unwrap().len();
            fixtures.finish().unwrap();
        }
        assert_eq!(reader::REVIEWED_CASES.len(), 99);
        assert_eq!(rows, 339);
        println!(
            "input-only proof:99 reviewed scenarios,339 actual native rows; zero wallet observations"
        );
    }
}
