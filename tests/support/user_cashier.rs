//! Actual source Cashier holder/wallet relations only; billing ecosystem is outside these cases.

use jwallet::{
    models::{HolderRef, ModelOwner},
    state::WalletKey,
};
use laravel::model::model;
use laravel::time::Timestamp;

#[model(table = "testsusers")]
pub struct UserCashierRecord {
    pub id: u64,
    pub name: String,
    pub email: String,
    pub created_at: Option<Timestamp>,
    pub updated_at: Option<Timestamp>,
}
pub struct UserCashier {
    pub record: UserCashierRecord,
    holder: HolderRef,
}
impl UserCashier {
    pub async fn wallet(&self) -> Result<std::sync::Arc<jwallet::models::Wallet>, jwallet::Error> {
        laravel::resolve::<jwallet::wallet::WalletService>()
            .await
            .map_err(jwallet::Error::from_framework_transport)?
            .wallet_for(self)
            .await
    }
    pub async fn create_wallet(
        &self,
        attributes: jwallet::records::Attributes,
    ) -> Result<std::sync::Arc<jwallet::models::Wallet>, jwallet::Error> {
        laravel::resolve::<jwallet::wallet::WalletService>()
            .await
            .map_err(jwallet::Error::from_framework_transport)?
            .create_wallet(self, attributes)
            .await
    }
    pub fn from_record(record: UserCashierRecord) -> Self {
        let key = i64::try_from(record.id).expect("native UserCashier key fits PHP integer");
        Self {
            record,
            holder: HolderRef::new(
                "Bavix\\Wallet\\Test\\Infra\\Models\\UserCashier",
                WalletKey::Integer(key),
            ),
        }
    }
    pub fn key(&self) -> i64 {
        i64::try_from(self.record.id).expect("native UserCashier key fits PHP integer")
    }
}
impl ModelOwner for UserCashier {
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
pub struct UserCashierFactory;
impl UserCashierFactory {
    pub async fn create_materialized(
        fixture: super::native_fixtures::MaterializedUserFixture,
    ) -> Result<UserCashier, Box<dyn std::error::Error + Send + Sync>> {
        let _: i64 = fixture.id.try_into()?;
        super::native_fixtures::ensure_users_table().await?;
        let record = laravel::model::create!(UserCashierRecord {
            id: fixture.id,
            name: fixture.name,
            email: fixture.email,
            created_at: fixture.created_at,
            updated_at: fixture.updated_at
        })
        .await?;
        Ok(UserCashier::from_record(record))
    }

    pub async fn create() -> Result<UserCashier, Box<dyn std::error::Error + Send + Sync>> {
        super::native_fixtures::ensure_users_table().await?;
        let sequence = laravel::db::table("testsusers").count().await? + 1;
        let record = laravel::model::create!(UserCashierRecord {
            name: format!("UserCashier {sequence}"),
            email: format!("user-cashier-{sequence}@example.test")
        })
        .await?;
        Ok(UserCashier::from_record(record))
    }
}
#[cfg(test)]
mod fixture_checks {
    use super::*;
    #[laravel::test(app=crate::support::create_app)]
    async fn cashier_factory_persists_real_native_holder_with_general_model_identity(
        _app: laravel::Application,
    ) {
        let first = UserCashierFactory::create().await.unwrap();
        let stored = UserCashierRecord::find(first.record.id)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(stored.email, first.record.email);
        assert_eq!(first.key(), i64::try_from(stored.id).unwrap());
        assert_eq!(
            first.holder_ref().kind,
            "Bavix\\Wallet\\Test\\Infra\\Models\\UserCashier"
        );
        assert_eq!(UserCashierRecord::query().count().await.unwrap(), 1);
    }
}
