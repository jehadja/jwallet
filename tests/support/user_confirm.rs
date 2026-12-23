//! Real native-record UserConfirm fixtures; wallet behavior stays in the package.

use std::sync::Arc;

use jwallet::{
    models::{HolderRef, Transaction, Wallet},
    state::WalletKey,
    wallet::WalletService,
};
use laravel::model::model;
use laravel::time::Timestamp;

#[model(table = "testsusers")]
pub struct UserConfirmRecord {
    pub id: u64,
    pub name: String,
    pub email: String,
    pub created_at: Option<Timestamp>,
    pub updated_at: Option<Timestamp>,
}

pub struct UserConfirm {
    pub record: UserConfirmRecord,
    holder: HolderRef,
}

impl UserConfirm {
    pub async fn deposit_with_options(
        &self,
        amount: impl Into<jwallet::MinorAmount>,
        meta: Option<jwallet::Metadata>,
        confirmed: bool,
    ) -> Result<Arc<Transaction>, jwallet::Error> {
        laravel::resolve::<WalletService>()
            .await
            .map_err(jwallet::Error::from_framework_transport)?
            .deposit(self, amount, meta, confirmed)
            .await
    }

    pub async fn withdraw_with_options(
        &self,
        amount: impl Into<jwallet::MinorAmount>,
        meta: Option<jwallet::Metadata>,
        confirmed: bool,
    ) -> Result<Arc<Transaction>, jwallet::Error> {
        laravel::resolve::<WalletService>()
            .await
            .map_err(jwallet::Error::from_framework_transport)?
            .withdraw(self, amount, meta, confirmed)
            .await
    }

    pub async fn confirm(&self, transaction: &Transaction) -> Result<bool, jwallet::Error> {
        laravel::resolve::<WalletService>()
            .await
            .map_err(jwallet::Error::from_framework_transport)?
            .confirm(self, transaction)
            .await
    }
    pub async fn reset_confirm(&self, transaction: &Transaction) -> Result<bool, jwallet::Error> {
        laravel::resolve::<WalletService>()
            .await
            .map_err(jwallet::Error::from_framework_transport)?
            .reset_confirm(self, transaction)
            .await
    }
    pub fn from_record(record: UserConfirmRecord) -> Self {
        let key = i64::try_from(record.id).expect("fixture UserConfirm ID fits PHP integer range");
        Self {
            record,
            holder: HolderRef::new(
                "Bavix\\Wallet\\Test\\Infra\\Models\\UserConfirm",
                WalletKey::Integer(key),
            ),
        }
    }

    pub fn key(&self) -> i64 {
        i64::try_from(self.record.id)
            .expect("fixture UserConfirm ID fits the PHP 64-bit integer boundary")
    }

    pub async fn wallet(&self) -> Result<Arc<Wallet>, jwallet::Error> {
        let service = laravel::resolve::<WalletService>()
            .await
            .map_err(jwallet::Error::from_framework_transport)?;
        service.wallet_for(self).await
    }

    pub async fn deposit(
        &self,
        amount: impl Into<jwallet::MinorAmount>,
    ) -> Result<Arc<Transaction>, jwallet::Error> {
        laravel::resolve::<WalletService>()
            .await
            .map_err(jwallet::Error::from_framework_transport)?
            .deposit(self, amount, None, true)
            .await
    }

    pub async fn balance_int(&self) -> Result<i64, jwallet::Error> {
        laravel::resolve::<WalletService>()
            .await
            .map_err(jwallet::Error::from_framework_transport)?
            .balance_int(self)
            .await
    }
}

impl jwallet::models::WalletOwner for UserConfirm {
    fn model_object(&self) -> Option<&jwallet::cast::ModelObject> {
        Some(self)
    }
    fn owned_model(&self) -> Option<std::sync::Arc<dyn jwallet::models::PayableModel>> {
        Some(std::sync::Arc::new(Self::from_record(self.record.clone())))
    }
    fn holder_ref(&self) -> &HolderRef {
        &self.holder
    }
}

pub struct UserConfirmFactory;

impl UserConfirmFactory {
    pub async fn create_materialized(
        fixture: super::native_fixtures::MaterializedUserFixture,
    ) -> Result<UserConfirm, Box<dyn std::error::Error + Send + Sync>> {
        let _: i64 = fixture.id.try_into()?;
        super::native_fixtures::ensure_users_table().await?;
        let record = laravel::model::create!(UserConfirmRecord {
            id: fixture.id,
            name: fixture.name,
            email: fixture.email,
            created_at: fixture.created_at,
            updated_at: fixture.updated_at
        })
        .await?;
        Ok(UserConfirm::from_record(record))
    }

    pub async fn create() -> Result<UserConfirm, Box<dyn std::error::Error + Send + Sync>> {
        super::native_fixtures::ensure_users_table().await?;
        let sequence = laravel::db::table("testsusers").count().await? + 1;
        let record = laravel::model::create!(UserConfirmRecord {
            name: format!("UserConfirm {sequence}"),
            email: format!("user-confirm-{sequence}@example.test"),
        })
        .await?;
        Ok(UserConfirm::from_record(record))
    }
}

#[cfg(test)]
mod fixture_checks {
    use super::*;

    #[laravel::test(app = crate::support::create_app)]
    async fn user_confirm_factory_persists_native_rows_and_distinct_materialized_fields(
        _app: laravel::Application,
    ) {
        let first = UserConfirmFactory::create().await.unwrap();
        let second = UserConfirmFactory::create().await.unwrap();
        let stored = UserConfirmRecord::find(first.record.id)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(stored.id, first.record.id);
        assert_eq!(stored.name, first.record.name);
        assert_eq!(stored.email, first.record.email);
        assert_ne!(first.key(), second.key());
        assert_ne!(first.record.email, second.record.email);
        assert!(stored.created_at.is_some());
        assert!(stored.updated_at.is_some());
        assert_eq!(UserConfirmRecord::query().count().await.unwrap(), 2);
    }
}
