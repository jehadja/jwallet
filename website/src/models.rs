use jwallet::{
    models::{HolderRef, PayableModel, WalletOwner, WalletTarget},
    product::{Customer, Product},
    state::WalletKey,
};
use std::sync::Arc;

#[laravel::model::model(table = "users")]
struct UserRecord {
    pub id: i64,
    pub name: String,
}

#[laravel::model::model(table = "items")]
struct ItemRecord {
    pub id: i64,
    pub price: String,
}

pub async fn register_loaders() -> laravel::Result<()> {
    let registry = laravel::resolve::<jwallet::models::PayableModelRegistry>().await?;
    registry.register("User", |key| async move {
        let WalletKey::Integer(id) = key else {
            return Ok(None);
        };
        Ok(User::find(id).await?.map(Arc::new))
    });
    registry.register("Item", |key| async move {
        let WalletKey::Integer(id) = key else {
            return Ok(None);
        };
        Ok(Item::find(id).await?.map(Arc::new))
    });
    Ok(())
}

pub struct User(HolderRef);

impl User {
    pub async fn find(id: i64) -> Result<Option<Self>, jwallet::Error> {
        Ok(UserRecord::find(id)
            .await
            .map_err(jwallet::Error::from_framework_transport)?
            .map(|record| Self(HolderRef::new("User", WalletKey::Integer(record.id)))))
    }
}

impl WalletOwner for User {
    fn holder_ref(&self) -> &HolderRef {
        &self.0
    }
    fn model_object(&self) -> Option<&jwallet::cast::ModelObject> {
        Some(self)
    }
    fn owned_model(&self) -> Option<Arc<dyn PayableModel>> {
        Some(Arc::new(Self(HolderRef::new(
            self.0.kind.clone(),
            self.0.key.clone()?,
        ))))
    }
    fn customer(&self) -> Option<&dyn Customer> {
        Some(self)
    }
}

impl Customer for User {
    fn wallet_target(&self) -> WalletTarget<'_> {
        WalletTarget::Holder(self)
    }
}

pub struct Item(HolderRef, String);

impl Item {
    pub async fn find(id: i64) -> Result<Option<Self>, jwallet::Error> {
        Ok(ItemRecord::find(id)
            .await
            .map_err(jwallet::Error::from_framework_transport)?
            .map(|record| {
                Self(
                    HolderRef::new("Item", WalletKey::Integer(record.id)),
                    record.price,
                )
            }))
    }
}

impl WalletOwner for Item {
    fn holder_ref(&self) -> &HolderRef {
        &self.0
    }
    fn model_object(&self) -> Option<&jwallet::cast::ModelObject> {
        Some(self)
    }
}

#[async_trait::async_trait]
impl Product for Item {
    async fn amount_product(
        &self,
        _: &dyn Customer,
    ) -> Result<jwallet::MinorAmount, jwallet::Error> {
        Ok(self.1.clone().into())
    }
    fn meta_product(&self) -> Option<jwallet::Metadata> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use jwallet::{records::AttributeValue, wallet::WalletService};

    #[laravel::test(app = crate::create)]
    async fn readme_named_wallet_and_eager_loading(_app: laravel::Application) {
        jwallet::create_tables().await.unwrap();
        let db = laravel::db::default_connection().unwrap();
        db.query("CREATE TABLE users (id INTEGER PRIMARY KEY, name TEXT NOT NULL)")
            .statement()
            .await
            .unwrap();
        db.query("INSERT INTO users VALUES (1, 'Sam')")
            .statement()
            .await
            .unwrap();
        register_loaders().await.unwrap();
        let user = User::find(1).await.unwrap().unwrap();
        let wallet = laravel::resolve::<WalletService>().await.unwrap();
        let savings = wallet
            .create_wallet(
                &user,
                vec![("name".into(), AttributeValue::Text("Savings".into()))],
            )
            .await
            .unwrap();
        let same = wallet.get_wallet_or_fail(&user, "savings").await.unwrap();
        assert_eq!(savings.uuid(), same.uuid());
        wallet
            .load_default_wallet_relations(&[&user], true)
            .await
            .unwrap();
        wallet
            .load_named_wallet_relations(&user, true)
            .await
            .unwrap();
        assert!(wallet.has_wallet(&user, "savings").await.unwrap());
    }
}
