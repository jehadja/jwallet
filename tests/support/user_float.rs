//! Real native-record UserFloat fixtures; wallet behavior stays in the package.

use std::sync::Arc;

use jwallet::{
    models::{HolderRef, Transaction, Wallet},
    state::WalletKey,
    wallet::WalletService,
};
use laravel::model::model;
use laravel::time::Timestamp;

#[model(table = "testsusers")]
pub struct UserFloatRecord {
    pub id: u64,
    pub name: String,
    pub email: String,
    pub created_at: Option<Timestamp>,
    pub updated_at: Option<Timestamp>,
}

pub struct UserFloat {
    pub record: UserFloatRecord,
    holder: HolderRef,
}

impl UserFloat {
    pub async fn transactions(&self) -> laravel::Result<jwallet::models::TransactionQuery> {
        Ok(laravel::resolve::<WalletService>()
            .await?
            .transactions(self)
            .await?)
    }

    pub async fn refresh(&mut self) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        let record = UserFloatRecord::find(self.record.id)
            .await?
            .ok_or("native fixture holder no longer exists")?;
        *self = Self::from_record(record);
        Ok(())
    }

    pub async fn deposit_float(
        &self,
        amount: impl Into<jwallet::NumberInput>,
    ) -> Result<Arc<Transaction>, jwallet::Error> {
        self.deposit_float_with_options(amount, None, true).await
    }
    pub async fn deposit_float_with_options(
        &self,
        amount: impl Into<jwallet::NumberInput>,
        meta: Option<jwallet::Metadata>,
        confirmed: bool,
    ) -> Result<Arc<Transaction>, jwallet::Error> {
        laravel::resolve::<WalletService>()
            .await
            .map_err(jwallet::Error::from_framework_transport)?
            .deposit_float(self, amount, meta, confirmed)
            .await
    }
    pub async fn withdraw_float(
        &self,
        amount: impl Into<jwallet::NumberInput>,
    ) -> Result<Arc<Transaction>, jwallet::Error> {
        self.withdraw_float_with_options(amount, None, true).await
    }
    pub async fn withdraw_float_with_options(
        &self,
        amount: impl Into<jwallet::NumberInput>,
        meta: Option<jwallet::Metadata>,
        confirmed: bool,
    ) -> Result<Arc<Transaction>, jwallet::Error> {
        laravel::resolve::<WalletService>()
            .await
            .map_err(jwallet::Error::from_framework_transport)?
            .withdraw_float(self, amount, meta, confirmed)
            .await
    }
    pub async fn force_withdraw_float(
        &self,
        amount: impl Into<jwallet::NumberInput>,
    ) -> Result<Arc<Transaction>, jwallet::Error> {
        self.force_withdraw_float_with_options(amount, None, true)
            .await
    }
    pub async fn force_withdraw_float_with_options(
        &self,
        amount: impl Into<jwallet::NumberInput>,
        meta: Option<jwallet::Metadata>,
        confirmed: bool,
    ) -> Result<Arc<Transaction>, jwallet::Error> {
        laravel::resolve::<WalletService>()
            .await
            .map_err(jwallet::Error::from_framework_transport)?
            .force_withdraw_float(self, amount, meta, confirmed)
            .await
    }
    pub async fn can_withdraw_float(
        &self,
        amount: impl Into<jwallet::NumberInput>,
    ) -> Result<bool, jwallet::Error> {
        laravel::resolve::<WalletService>()
            .await
            .map_err(jwallet::Error::from_framework_transport)?
            .can_withdraw_float(self, amount)
            .await
    }
    pub async fn transfer_float(
        &self,
        other: &Self,
        amount: impl Into<jwallet::NumberInput>,
    ) -> Result<Arc<jwallet::models::Transfer>, jwallet::Error> {
        laravel::resolve::<WalletService>()
            .await
            .map_err(jwallet::Error::from_framework_transport)?
            .transfer_float(
                jwallet::models::WalletTarget::Holder(self),
                jwallet::models::WalletTarget::Holder(other),
                amount,
                None,
            )
            .await
    }
    pub async fn safe_transfer_float(
        &self,
        other: &Self,
        amount: impl Into<jwallet::NumberInput>,
    ) -> Result<Option<Arc<jwallet::models::Transfer>>, jwallet::Error> {
        laravel::resolve::<WalletService>()
            .await
            .map_err(jwallet::Error::from_framework_transport)?
            .safe_transfer_float(
                jwallet::models::WalletTarget::Holder(self),
                jwallet::models::WalletTarget::Holder(other),
                amount,
                None,
            )
            .await
    }
    pub async fn force_transfer_float(
        &self,
        other: &Self,
        amount: impl Into<jwallet::NumberInput>,
    ) -> Result<Arc<jwallet::models::Transfer>, jwallet::Error> {
        laravel::resolve::<WalletService>()
            .await
            .map_err(jwallet::Error::from_framework_transport)?
            .force_transfer_float(
                jwallet::models::WalletTarget::Holder(self),
                jwallet::models::WalletTarget::Holder(other),
                amount,
                None,
            )
            .await
    }
    pub fn from_record(record: UserFloatRecord) -> Self {
        let key = i64::try_from(record.id).expect("fixture UserFloat ID fits PHP integer range");
        Self {
            record,
            holder: HolderRef::new(
                "Bavix\\Wallet\\Test\\Infra\\Models\\UserFloat",
                WalletKey::Integer(key),
            ),
        }
    }

    pub fn key(&self) -> i64 {
        i64::try_from(self.record.id)
            .expect("fixture UserFloat ID fits the PHP 64-bit integer boundary")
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

    pub async fn withdraw(
        &self,
        amount: impl Into<jwallet::MinorAmount>,
    ) -> Result<Arc<Transaction>, jwallet::Error> {
        laravel::resolve::<WalletService>()
            .await
            .map_err(jwallet::Error::from_framework_transport)?
            .withdraw(self, amount, None, true)
            .await
    }

    pub async fn balance(&self) -> Result<String, jwallet::Error> {
        laravel::resolve::<WalletService>()
            .await
            .map_err(jwallet::Error::from_framework_transport)?
            .balance(self)
            .await
    }

    pub async fn balance_int(&self) -> Result<i64, jwallet::Error> {
        laravel::resolve::<WalletService>()
            .await
            .map_err(jwallet::Error::from_framework_transport)?
            .balance_int(self)
            .await
    }

    pub async fn balance_float(&self) -> Result<String, jwallet::Error> {
        laravel::resolve::<WalletService>()
            .await
            .map_err(jwallet::Error::from_framework_transport)?
            .balance_float(self)
            .await
    }

    pub async fn balance_float_num(&self) -> Result<f64, jwallet::Error> {
        laravel::resolve::<WalletService>()
            .await
            .map_err(jwallet::Error::from_framework_transport)?
            .balance_float_num(self)
            .await
    }
}

impl jwallet::models::WalletOwner for UserFloat {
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

pub struct UserFloatFactory;

impl UserFloatFactory {
    pub async fn create_materialized(
        fixture: super::native_fixtures::MaterializedUserFixture,
    ) -> Result<UserFloat, Box<dyn std::error::Error + Send + Sync>> {
        let _: i64 = fixture.id.try_into()?;
        super::native_fixtures::ensure_users_table().await?;
        let record = laravel::model::create!(UserFloatRecord {
            id: fixture.id,
            name: fixture.name,
            email: fixture.email,
            created_at: fixture.created_at,
            updated_at: fixture.updated_at
        })
        .await?;
        Ok(UserFloat::from_record(record))
    }

    pub async fn create() -> Result<UserFloat, Box<dyn std::error::Error + Send + Sync>> {
        super::native_fixtures::ensure_users_table().await?;
        let sequence = laravel::db::table("testsusers").count().await? + 1;
        let record = laravel::model::create!(UserFloatRecord {
            name: format!("UserFloat {sequence}"),
            email: format!("user-float-{sequence}@example.test"),
        })
        .await?;
        Ok(UserFloat::from_record(record))
    }
}

#[cfg(test)]
mod fixture_checks {
    use super::*;

    #[laravel::test(app = crate::support::create_app)]
    async fn user_float_factory_persists_native_rows_and_distinct_materialized_fields(
        _app: laravel::Application,
    ) {
        let first = UserFloatFactory::create().await.unwrap();
        let second = UserFloatFactory::create().await.unwrap();
        let stored = UserFloatRecord::find(first.record.id)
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
        assert_eq!(UserFloatRecord::query().count().await.unwrap(), 2);
    }
}
