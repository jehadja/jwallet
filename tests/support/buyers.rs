//! Real native-record Buyer fixtures; wallet behavior stays in the package.

use std::sync::Arc;

use jwallet::{
    models::{HolderRef, Transaction, Wallet},
    state::WalletKey,
    wallet::WalletService,
};
use laravel::model::model;
use laravel::time::Timestamp;

#[model(table = "testsusers")]
pub struct BuyerRecord {
    pub id: u64,
    pub name: String,
    pub email: String,
    pub created_at: Option<Timestamp>,
    pub updated_at: Option<Timestamp>,
}

pub struct Buyer {
    pub record: BuyerRecord,
    holder: HolderRef,
}

impl Buyer {
    pub async fn with_wallet_transactions(
        ids: &[i64],
        per_page: u64,
    ) -> Result<Vec<Self>, Box<dyn std::error::Error + Send + Sync>> {
        let page = BuyerRecord::query()
            .filter(laravel::db::col("id").is_in(ids.iter().copied()))
            .paginate(per_page)
            .await?;
        let buyers: Vec<Self> = page
            .into_items()
            .into_iter()
            .map(Self::from_record)
            .collect();
        let owners: Vec<&dyn jwallet::models::ModelOwner> = buyers
            .iter()
            .map(|buyer| buyer as &dyn jwallet::models::ModelOwner)
            .collect();
        laravel::resolve::<WalletService>()
            .await?
            .load_default_wallet_relations(&owners, true)
            .await?;
        Ok(buyers)
    }
    pub async fn find(key: i64) -> Result<Option<Self>, Box<dyn std::error::Error + Send + Sync>> {
        Ok(BuyerRecord::find(u64::try_from(key)?)
            .await?
            .map(Self::from_record))
    }
    pub async fn transactions(&self) -> laravel::Result<jwallet::models::TransactionQuery> {
        Ok(laravel::resolve::<WalletService>()
            .await?
            .transactions(self)
            .await?)
    }
    pub async fn transfers(&self) -> laravel::Result<jwallet::models::TransferQuery> {
        Ok(laravel::resolve::<WalletService>()
            .await?
            .transfers(self)
            .await?)
    }
    pub async fn received_transfers(&self) -> laravel::Result<jwallet::models::TransferQuery> {
        Ok(laravel::resolve::<WalletService>()
            .await?
            .received_transfers(self)
            .await?)
    }
    pub async fn transfer(
        &self,
        other: &Self,
        amount: impl Into<jwallet::MinorAmount>,
    ) -> Result<Arc<jwallet::models::Transfer>, jwallet::Error> {
        laravel::resolve::<WalletService>()
            .await
            .map_err(jwallet::Error::from_framework_transport)?
            .transfer(
                jwallet::models::WalletTarget::Holder(self),
                jwallet::models::WalletTarget::Holder(other),
                amount,
                None,
            )
            .await
    }
    pub async fn force_transfer(
        &self,
        receiver: &dyn jwallet::models::WalletOwner,
        amount: impl Into<jwallet::MinorAmount>,
    ) -> Result<Arc<jwallet::models::Transfer>, jwallet::Error> {
        laravel::resolve::<WalletService>()
            .await
            .map_err(jwallet::Error::from_framework_transport)?
            .force_transfer(
                jwallet::models::WalletTarget::Holder(self),
                jwallet::models::WalletTarget::Holder(receiver),
                amount,
                None,
            )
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
    pub async fn transfer_with_extra(
        &self,
        other: &Self,
        amount: impl Into<jwallet::MinorAmount>,
        extra: Option<jwallet::transfer::TransferExtra>,
    ) -> Result<Arc<jwallet::models::Transfer>, jwallet::Error> {
        laravel::resolve::<WalletService>()
            .await
            .map_err(jwallet::Error::from_framework_transport)?
            .transfer(
                jwallet::models::WalletTarget::Holder(self),
                jwallet::models::WalletTarget::Holder(other),
                amount,
                extra,
            )
            .await
    }
    pub async fn force_transfer_with_extra(
        &self,
        receiver: &dyn jwallet::models::WalletOwner,
        amount: impl Into<jwallet::MinorAmount>,
        extra: Option<jwallet::transfer::TransferExtra>,
    ) -> Result<Arc<jwallet::models::Transfer>, jwallet::Error> {
        laravel::resolve::<WalletService>()
            .await
            .map_err(jwallet::Error::from_framework_transport)?
            .force_transfer(
                jwallet::models::WalletTarget::Holder(self),
                jwallet::models::WalletTarget::Holder(receiver),
                amount,
                extra,
            )
            .await
    }
    pub fn from_record(record: BuyerRecord) -> Self {
        let key = i64::try_from(record.id).expect("fixture Buyer ID fits PHP integer range");
        Self {
            record,
            holder: HolderRef::new(
                "Bavix\\Wallet\\Test\\Infra\\Models\\Buyer",
                WalletKey::Integer(key),
            ),
        }
    }

    pub fn key(&self) -> i64 {
        i64::try_from(self.record.id)
            .expect("fixture Buyer ID fits the PHP 64-bit integer boundary")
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

    pub async fn force_withdraw(
        &self,
        amount: impl Into<jwallet::MinorAmount>,
    ) -> Result<Arc<Transaction>, jwallet::Error> {
        laravel::resolve::<WalletService>()
            .await
            .map_err(jwallet::Error::from_framework_transport)?
            .force_withdraw(self, amount, None, true)
            .await
    }

    pub async fn can_withdraw(
        &self,
        amount: impl Into<jwallet::MinorAmount>,
        allow_zero: bool,
    ) -> Result<bool, jwallet::Error> {
        laravel::resolve::<WalletService>()
            .await
            .map_err(jwallet::Error::from_framework_transport)?
            .can_withdraw(self, amount, allow_zero)
            .await
    }

    pub async fn relation_loaded(&self, relation: &str) -> Result<bool, jwallet::Error> {
        laravel::resolve::<WalletService>()
            .await
            .map_err(jwallet::Error::from_framework_transport)?
            .relation_loaded(self, relation)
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
}

impl jwallet::models::WalletOwner for Buyer {
    fn model_object(&self) -> Option<&jwallet::cast::ModelObject> {
        Some(self)
    }
    fn owned_model(&self) -> Option<std::sync::Arc<dyn jwallet::models::PayableModel>> {
        Some(std::sync::Arc::new(Self::from_record(self.record.clone())))
    }
    fn customer(&self) -> Option<&dyn jwallet::product::Customer> {
        Some(self)
    }
    fn holder_ref(&self) -> &HolderRef {
        &self.holder
    }
}

impl jwallet::product::Customer for Buyer {
    fn wallet_target(&self) -> jwallet::models::WalletTarget<'_> {
        jwallet::models::WalletTarget::Holder(self)
    }
}

pub struct BuyerFactory;

impl BuyerFactory {
    pub async fn create_materialized(
        fixture: super::native_fixtures::MaterializedUserFixture,
    ) -> Result<Buyer, Box<dyn std::error::Error + Send + Sync>> {
        let _: i64 = fixture.id.try_into()?;
        super::native_fixtures::ensure_users_table().await?;
        let record = laravel::model::create!(BuyerRecord {
            id: fixture.id,
            name: fixture.name,
            email: fixture.email,
            created_at: fixture.created_at,
            updated_at: fixture.updated_at
        })
        .await?;
        Ok(Buyer::from_record(record))
    }

    pub async fn create() -> Result<Buyer, Box<dyn std::error::Error + Send + Sync>> {
        super::native_fixtures::ensure_users_table().await?;
        let sequence = laravel::db::table("testsusers").count().await? + 1;
        let record = laravel::model::create!(BuyerRecord {
            name: format!("Buyer {sequence}"),
            email: format!("buyer-{sequence}@example.test"),
        })
        .await?;
        Ok(Buyer::from_record(record))
    }
}

#[cfg(test)]
mod fixture_checks {
    use super::*;

    #[laravel::test(app = crate::support::create_app)]
    async fn buyer_factory_persists_native_rows_and_distinct_materialized_fields(
        _app: laravel::Application,
    ) {
        let first = BuyerFactory::create().await.unwrap();
        let second = BuyerFactory::create().await.unwrap();
        let stored = BuyerRecord::find(first.record.id).await.unwrap().unwrap();
        assert_eq!(stored.id, first.record.id);
        assert_eq!(stored.name, first.record.name);
        assert_eq!(stored.email, first.record.email);
        assert_ne!(first.key(), second.key());
        assert_ne!(first.record.email, second.record.email);
        assert!(stored.created_at.is_some());
        assert!(stored.updated_at.is_some());
        assert_eq!(BuyerRecord::query().count().await.unwrap(), 2);
    }
}
