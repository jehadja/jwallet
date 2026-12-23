//! Fixture-only mapping of the source Manager's UUID column/incrementing int-key mismatch.
//! The SQL row retains its UUID. Creation keys come from the observed native driver route.
use jwallet::{
    models::{HolderRef, WalletOwner},
    records::AttributeValue,
    state::WalletKey,
};
use laravel::model::model;
use laravel::time::Timestamp;

#[model(table = "testsmanagers")]
pub struct ManagerRecord {
    pub id: String,
    pub name: String,
    pub email: String,
    pub created_at: Option<Timestamp>,
    pub updated_at: Option<Timestamp>,
}
pub struct Manager {
    pub record: ManagerRecord,
    public_key: i64,
    raw_id: AttributeValue,
    holder: HolderRef,
}
impl Manager {
    pub fn key(&self) -> i64 {
        self.public_key
    }
    pub fn raw_original_id(&self) -> AttributeValue {
        self.raw_id.clone()
    }
    pub async fn find(key: i64) -> laravel::Result<Option<Self>> {
        if laravel::db::default_connection()?.driver() != laravel::db::Driver::Sqlite {
            return Err(laravel::Error::msg(
                "Manager source key semantics are characterized only for SQLite",
            ));
        }
        let record = ManagerRecord::find(key.to_string()).await?;
        Ok(record.map(|record| Self {
            raw_id: AttributeValue::Text(record.id.clone()),
            record,
            public_key: key,
            holder: HolderRef::new(
                "Bavix\\Wallet\\Test\\Infra\\Models\\Manager",
                WalletKey::Integer(key),
            ),
        }))
    }
    pub async fn balance_int(&self) -> Result<i64, jwallet::Error> {
        laravel::resolve::<jwallet::wallet::WalletService>()
            .await
            .map_err(jwallet::Error::from_framework_transport)?
            .balance_int(self)
            .await
    }
}
impl WalletOwner for Manager {
    fn model_object(&self) -> Option<&jwallet::cast::ModelObject> {
        Some(self)
    }
    fn owned_model(&self) -> Option<std::sync::Arc<dyn jwallet::models::PayableModel>> {
        // MorphOneWallet retains the created holder with its relations removed.
        // Its observed incrementing key differs from the stored UUID, so a new
        // database lookup cannot replace that actual retained model instance.
        Some(std::sync::Arc::new(Self {
            record: self.record.clone(),
            public_key: self.public_key,
            raw_id: self.raw_id.clone(),
            holder: HolderRef::new(
                self.holder.kind.clone(),
                WalletKey::Integer(self.public_key),
            ),
        }))
    }
    fn holder_ref(&self) -> &HolderRef {
        &self.holder
    }
}
pub struct MaterializedManagerFixture {
    pub stored_uuid: String,
    pub name: String,
    pub email: String,
    pub created_at: Option<Timestamp>,
    pub updated_at: Option<Timestamp>,
}
pub struct ManagerFactory;

/// Source Eloquent's int-key cast, restricted to the UUID-shaped Manager fixture.
/// UUID numeric prefixes may contain an exponent. Only this fixture identifier
/// crosses IEEE-754; no wallet amount or production model conversion uses it.
pub(super) fn uuid_integer_key(uuid: &str) -> i64 {
    let bytes = uuid.as_bytes();
    let mut end = 0;
    while end < bytes.len() && bytes[end].is_ascii_digit() {
        end += 1;
    }
    if end == 0 {
        return 0;
    }
    if end < bytes.len() && matches!(bytes[end], b'e' | b'E') {
        let mut exponent_end = end + 1;
        if exponent_end < bytes.len() && matches!(bytes[exponent_end], b'+' | b'-') {
            exponent_end += 1;
        }
        let digits = exponent_end;
        while exponent_end < bytes.len() && bytes[exponent_end].is_ascii_digit() {
            exponent_end += 1;
        }
        if exponent_end > digits {
            end = exponent_end;
        }
    }
    let value: f64 = uuid[..end]
        .parse()
        .expect("the observed UUID numeric prefix is valid");
    // Actual PHP Manager observations distinguish infinity -> 0 from finite
    // out-of-range -> i64::MAX. Native Rust casts truncate and saturate the latter.
    if value.is_finite() { value as i64 } else { 0 }
}

impl ManagerFactory {
    pub async fn create() -> Result<Manager, Box<dyn std::error::Error + Send + Sync>> {
        let timestamp = laravel::now().timestamp();
        Self::create_materialized(MaterializedManagerFixture {
            stored_uuid: laravel::str::uuid().to_string(),
            name: "Standalone Manager".into(),
            email: format!("manager-{}@example.test", laravel::str::uuid()),
            created_at: Some(timestamp),
            updated_at: Some(timestamp),
        })
        .await
    }
    pub async fn create_materialized(
        fixture: MaterializedManagerFixture,
    ) -> Result<Manager, Box<dyn std::error::Error + Send + Sync>> {
        let driver = laravel::db::default_connection()?.driver();
        ensure_managers_table().await?;
        let record = laravel::model::create!(ManagerRecord {
            id: fixture.stored_uuid,
            name: fixture.name,
            email: fixture.email,
            created_at: fixture.created_at,
            updated_at: fixture.updated_at
        })
        .await?;
        let uuid = record.id.clone();
        let (public_key, raw_id) = match driver {
            laravel::db::Driver::Sqlite => {
                let rowid =
                    laravel::db::query!("SELECT rowid FROM testsmanagers WHERE id = {uuid}")
                        .scalar::<i64>()
                        .await?
                        .ok_or("inserted actual native Manager row is missing")?;
                (rowid, AttributeValue::Integer(rowid))
            }
            laravel::db::Driver::Postgres => (uuid_integer_key(&uuid), AttributeValue::Text(uuid)),
            laravel::db::Driver::MySql | laravel::db::Driver::MariaDb => {
                // Actual insertGetId on a UUID/non-auto-increment column returns 0,
                // which Eloquent installs on the created instance, not on the row.
                (0, AttributeValue::Integer(0))
            }
        };
        Ok(Manager {
            record,
            public_key,
            raw_id,
            holder: HolderRef::new(
                "Bavix\\Wallet\\Test\\Infra\\Models\\Manager",
                WalletKey::Integer(public_key),
            ),
        })
    }
}
pub(super) async fn ensure_managers_table() -> laravel::Result<()> {
    let connection = laravel::db::default_connection()?;
    if !connection.schema().has_table("testsmanagers").await? {
        connection
            .schema()
            .create("testsmanagers", |table| {
                table.string("id").length(36).primary();
                table.string("name");
                table.string("email");
                table.timestamp("created_at").nullable();
                table.timestamp("updated_at").nullable();
            })
            .await?;
    }
    Ok(())
}

#[cfg(test)]
mod fixture_checks {
    use super::*;

    #[test]
    fn postgres_manager_uuid_key_cast_matches_actual_reference_values() {
        // Actual final Manager::getKey(), not guessed UUID parsing or wallet arithmetic:
        // docs/analysis/manager-backend-reference/run-v3-uuid-overflow/.
        for (uuid, expected) in [
            ("12345678-1234-4123-8123-123456789abc", 12_345_678),
            ("abcdef12-1234-4123-8123-123456789abc", 0),
            ("1e000002-1234-4123-8123-123456789abc", 100),
            ("1e999999-1234-4123-8123-123456789abc", 0),
            ("1e000020-1234-4123-8123-123456789abc", i64::MAX),
            ("9e000019-1234-4123-8123-123456789abc", i64::MAX),
            ("1234567e-0001-4123-8123-123456789abc", 123_456),
            ("1234567e-9999-4123-8123-123456789abc", 0),
            ("1234567e-abcd-4123-8123-123456789abc", 1_234_567),
        ] {
            assert_eq!(uuid_integer_key(uuid), expected, "{uuid}");
        }
    }

    #[laravel::test(app=crate::support::create_app)]
    async fn native_manager_retains_uuid_row_and_actual_distinct_public_rowids(
        _app: laravel::Application,
    ) {
        let first = ManagerFactory::create().await.unwrap();
        let second = ManagerFactory::create().await.unwrap();
        assert_ne!(first.record.id, second.record.id);
        assert_ne!(first.key(), second.key());
        let stored = ManagerRecord::find(first.record.id.clone())
            .await
            .unwrap()
            .unwrap();
        assert_eq!(stored.id, first.record.id);
        let uuid = first.record.id.clone();
        let actual_rowid = laravel::db::query!("SELECT rowid FROM testsmanagers WHERE id = {uuid}")
            .scalar::<i64>()
            .await
            .unwrap()
            .unwrap();
        assert_eq!(actual_rowid, first.key());
        assert!(
            matches!(first.raw_original_id(),AttributeValue::Integer(value) if value==actual_rowid)
        );
        assert_eq!(
            first.holder_ref().key,
            Some(WalletKey::Integer(actual_rowid))
        );
        assert!(Manager::find(first.key()).await.unwrap().is_none());
        assert!(Manager::find(second.key()).await.unwrap().is_none());
    }
}
