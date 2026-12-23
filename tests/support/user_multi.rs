//! Real UserMulti native holder input; named wallet behavior belongs to Jwallet.

use jwallet::{
    models::{HolderRef, WalletOwner},
    state::WalletKey,
};
use laravel::model::model;
use laravel::time::Timestamp;

#[model(table = "testsusers")]
pub struct UserMultiRecord {
    pub id: u64,
    pub name: String,
    pub email: String,
    pub created_at: Option<Timestamp>,
    pub updated_at: Option<Timestamp>,
}
pub struct UserMulti {
    pub record: UserMultiRecord,
    holder: HolderRef,
}
impl UserMulti {
    pub async fn relation_loaded(&self, relation: &str) -> Result<bool, jwallet::Error> {
        laravel::resolve::<jwallet::wallet::WalletService>()
            .await
            .map_err(jwallet::Error::from_framework_transport)?
            .relation_loaded(self, relation)
    }
    pub async fn find_with_wallet_transactions(
        key: i64,
    ) -> Result<Option<Self>, Box<dyn std::error::Error + Send + Sync>> {
        let found = Self::find(key).await?;
        if let Some(owner) = &found {
            laravel::resolve::<jwallet::wallet::WalletService>()
                .await?
                .load_named_wallet_relations(owner, true)
                .await?;
        }
        Ok(found)
    }
    pub fn is_same_payable(&self, other: Option<&dyn jwallet::models::PayableModel>) -> bool {
        super::native_identity::user_multi_is(self, other)
    }
    pub fn is_same(&self, other: &Self) -> bool {
        self.record.is(&other.record)
    }
    pub async fn wallet(&self) -> Result<std::sync::Arc<jwallet::models::Wallet>, jwallet::Error> {
        laravel::resolve::<jwallet::wallet::WalletService>()
            .await
            .map_err(jwallet::Error::from_framework_transport)?
            .wallet_for(self)
            .await
    }
    pub async fn balance_int(&self) -> Result<i64, jwallet::Error> {
        laravel::resolve::<jwallet::wallet::WalletService>()
            .await
            .map_err(jwallet::Error::from_framework_transport)?
            .balance_int(self)
            .await
    }
    pub async fn balance(&self) -> Result<String, jwallet::Error> {
        laravel::resolve::<jwallet::wallet::WalletService>()
            .await
            .map_err(jwallet::Error::from_framework_transport)?
            .balance(self)
            .await
    }
    pub async fn deposit(
        &self,
        amount: impl Into<jwallet::MinorAmount>,
    ) -> Result<std::sync::Arc<jwallet::models::Transaction>, jwallet::Error> {
        laravel::resolve::<jwallet::wallet::WalletService>()
            .await
            .map_err(jwallet::Error::from_framework_transport)?
            .deposit(self, amount, None, true)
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
    pub async fn get_wallet(
        &self,
        slug: &str,
    ) -> Result<Option<std::sync::Arc<jwallet::models::Wallet>>, jwallet::Error> {
        laravel::resolve::<jwallet::wallet::WalletService>()
            .await
            .map_err(jwallet::Error::from_framework_transport)?
            .get_wallet(self, slug)
            .await
    }
    pub async fn get_wallet_or_fail(
        &self,
        slug: &str,
    ) -> Result<std::sync::Arc<jwallet::models::Wallet>, jwallet::Error> {
        laravel::resolve::<jwallet::wallet::WalletService>()
            .await
            .map_err(jwallet::Error::from_framework_transport)?
            .get_wallet_or_fail(self, slug)
            .await
    }
    pub async fn has_wallet(&self, slug: &str) -> Result<bool, jwallet::Error> {
        laravel::resolve::<jwallet::wallet::WalletService>()
            .await
            .map_err(jwallet::Error::from_framework_transport)?
            .has_wallet(self, slug)
            .await
    }
    pub async fn loaded_wallets(
        &self,
    ) -> Result<Vec<std::sync::Arc<jwallet::models::Wallet>>, jwallet::Error> {
        laravel::resolve::<jwallet::wallet::WalletService>()
            .await
            .map_err(jwallet::Error::from_framework_transport)?
            .loaded_wallets(self)
            .await
    }
    pub async fn load_wallets(&self) -> Result<(), jwallet::Error> {
        laravel::resolve::<jwallet::wallet::WalletService>()
            .await
            .map_err(jwallet::Error::from_framework_transport)?
            .load_wallets(self)
            .await
    }
    pub async fn transactions(&self) -> laravel::Result<jwallet::models::TransactionQuery> {
        Ok(laravel::resolve::<jwallet::wallet::WalletService>()
            .await?
            .transactions(self)
            .await?)
    }
    pub async fn wallet_transactions(&self) -> laravel::Result<jwallet::models::TransactionQuery> {
        Ok(laravel::resolve::<jwallet::wallet::WalletService>()
            .await?
            .wallet_transactions(self)
            .await?)
    }
    pub async fn wallets(&self) -> laravel::Result<jwallet::models::WalletRelationQuery> {
        Ok(laravel::resolve::<jwallet::wallet::WalletService>()
            .await?
            .wallets(self))
    }
    pub fn from_record(record: UserMultiRecord) -> Self {
        let key = i64::try_from(record.id).expect("native UserMulti key fits PHP integer");
        Self {
            record,
            holder: HolderRef::new(
                "Bavix\\Wallet\\Test\\Infra\\Models\\UserMulti",
                WalletKey::Integer(key),
            ),
        }
    }
    pub fn key(&self) -> i64 {
        i64::try_from(self.record.id).expect("native UserMulti key fits PHP integer")
    }
    pub async fn find(key: i64) -> Result<Option<Self>, Box<dyn std::error::Error + Send + Sync>> {
        Ok(UserMultiRecord::find(u64::try_from(key)?)
            .await?
            .map(Self::from_record))
    }
    pub async fn refresh(&mut self) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        *self = Self::find(self.key())
            .await?
            .ok_or("native UserMulti row missing on refresh")?;
        Ok(())
    }
}
impl WalletOwner for UserMulti {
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
pub struct UserMultiFactory;
impl UserMultiFactory {
    pub async fn create_materialized(
        fixture: super::native_fixtures::MaterializedUserFixture,
    ) -> Result<UserMulti, Box<dyn std::error::Error + Send + Sync>> {
        let _: i64 = fixture.id.try_into()?;
        super::native_fixtures::ensure_users_table().await?;
        let record = laravel::model::create!(UserMultiRecord {
            id: fixture.id,
            name: fixture.name,
            email: fixture.email,
            created_at: fixture.created_at,
            updated_at: fixture.updated_at
        })
        .await?;
        Ok(UserMulti::from_record(record))
    }

    pub async fn create() -> Result<UserMulti, Box<dyn std::error::Error + Send + Sync>> {
        super::native_fixtures::ensure_users_table().await?;
        let sequence = laravel::db::table("testsusers").count().await? + 1;
        let record = laravel::model::create!(UserMultiRecord {
            name: format!("UserMulti {sequence}"),
            email: format!("user-multi-{sequence}@example.test")
        })
        .await?;
        Ok(UserMulti::from_record(record))
    }
}
#[cfg(test)]
mod fixture_checks {
    use super::*;
    #[laravel::test(app=crate::support::create_app)]
    async fn native_multi_holder_persistence_find_refresh_preserves_real_input(
        _app: laravel::Application,
    ) {
        let mut first = UserMultiFactory::create().await.unwrap();
        let second = UserMultiFactory::create().await.unwrap();
        let original = first.holder_ref().clone();
        let found = UserMulti::find(first.key()).await.unwrap().unwrap();
        assert_eq!(found.record.email, first.record.email);
        assert!(first.is_same(&found));
        assert_ne!(first.key(), second.key());
        assert!(!found.holder_ref().same_instance(&original));
        assert_eq!(
            first.holder_ref().key,
            Some(WalletKey::Integer(first.key()))
        );
        first.refresh().await.unwrap();
        assert_eq!(first.key(), found.key());
        assert!(!first.holder_ref().same_instance(&original));
        assert_eq!(UserMultiRecord::query().count().await.unwrap(), 2);
    }
}
