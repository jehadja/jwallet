//! Source Item has an absent unsaved state outside Laravel Rust's persisted models.
//! Native Model::Key is mandatory; Option<ModelKey> and a native unsaved constructor
//! are unavailable in pinned 0.2.0. Pending wrappers therefore contain no record/ID.

use jwallet::models::{HolderRef, WalletOwner};
use laravel::model::model;
use laravel::time::Timestamp;

#[model(table = "testsitems")]
pub struct ItemRecord {
    pub id: u64,
    pub name: String,
    pub price: i64,
    pub prices: Option<serde_json::Value>,
    pub quantity: i64,
    pub created_at: Option<Timestamp>,
    pub updated_at: Option<Timestamp>,
}

pub struct Item {
    pub record: Option<ItemRecord>,
    pub name: Option<String>,
    pub price: Option<i64>,
    pub quantity: Option<i64>,
    holder: HolderRef,
}

impl Item {
    pub async fn find_by_keys(ids: &[i64]) -> laravel::Result<Vec<Self>> {
        Ok(ItemRecord::query()
            .filter(laravel::db::col("id").is_in(ids.iter().copied()))
            .get()
            .await?
            .into_iter()
            .map(Self::from_record)
            .collect())
    }
    pub async fn bought_goods(
        &self,
        wallet_keys: &[Option<jwallet::state::WalletKey>],
    ) -> Result<jwallet::models::TransferQuery, jwallet::Error> {
        let wallet = laravel::resolve::<dyn jwallet::cast::WalletCast>()
            .await
            .map_err(jwallet::Error::from_framework_transport)?
            .get_wallet(jwallet::models::WalletTarget::Holder(self), true)
            .await?;
        Ok(jwallet::models::Transfer::query()
            .where_to_id(wallet.key())
            .where_status(jwallet::transfer::TransferStatus::Paid)
            .where_in_from_ids(wallet_keys))
    }
    pub fn from_record(record: ItemRecord) -> Self {
        let key = i64::try_from(record.id).expect("native source fixture key within PHP int range");
        Self {
            name: Some(record.name.clone()),
            price: Some(record.price),
            quantity: Some(record.quantity),
            record: Some(record),
            holder: HolderRef::new(
                "Bavix\\Wallet\\Test\\Infra\\Models\\Item",
                jwallet::state::WalletKey::Integer(key),
            ),
        }
    }
    pub fn new() -> Self {
        Self {
            record: None,
            name: None,
            price: None,
            quantity: None,
            holder: HolderRef::unsaved("Bavix\\Wallet\\Test\\Infra\\Models\\Item"),
        }
    }
}
impl Default for Item {
    fn default() -> Self {
        Self::new()
    }
}
impl WalletOwner for Item {
    fn model_object(&self) -> Option<&jwallet::cast::ModelObject> {
        Some(self)
    }
    fn holder_ref(&self) -> &HolderRef {
        &self.holder
    }
}

#[async_trait::async_trait]
impl jwallet::product::Product for Item {
    fn limited(&self) -> Option<&dyn jwallet::product::ProductLimited> {
        Some(self)
    }
    async fn amount_product(
        &self,
        customer: &dyn jwallet::product::Customer,
    ) -> Result<jwallet::MinorAmount, jwallet::Error> {
        source_amount(self.price, customer).await
    }
    fn meta_product(&self) -> Option<jwallet::Metadata> {
        None
    }
}
#[async_trait::async_trait]
impl jwallet::product::ProductLimited for Item {
    async fn can_buy(
        &self,
        customer: &dyn jwallet::product::Customer,
        quantity: i64,
        force: bool,
    ) -> Result<bool, jwallet::Error> {
        // Missing PHP attribute is null: comparison with a number uses boolean rules.
        let stocked = self
            .quantity
            .map_or(quantity == 0, |stock| stock >= quantity);
        if force || !stocked {
            return Ok(stocked);
        }
        source_not_purchased(customer, self).await
    }
}

#[cfg(test)]
mod support_checks {
    use super::*;
    #[laravel::test(app=crate::support::create_app)]
    async fn unsaved_item_has_no_record_key_or_database_effect(_app: laravel::Application) {
        ensure_items_table().await.unwrap();
        let before = ItemRecord::query().count().await.unwrap();
        let item = Item::new();
        assert!(item.record.is_none());
        assert!(item.holder_ref().key.is_none());
        assert!(item.name.is_none());
        assert!(item.price.is_none());
        assert!(item.quantity.is_none());
        assert_eq!(ItemRecord::query().count().await.unwrap(), before);
    }
}

/// Exact materialized PHP fixture inputs; standalone defaults are not replay seeds.
#[derive(Clone)]
pub struct MaterializedItemFixture {
    pub id: u64,
    pub name: String,
    pub price: i64,
    pub prices: Option<serde_json::Value>,
    pub quantity: i64,
    pub created_at: Option<Timestamp>,
    pub updated_at: Option<Timestamp>,
}

pub struct ItemFactory;
impl ItemFactory {
    pub async fn create(name: &str, price: i64, quantity: i64) -> laravel::Result<Item> {
        ensure_items_table().await?;
        let record = laravel::model::create!(ItemRecord {
            name: name.to_owned(),
            price: price,
            quantity: quantity
        })
        .await?;
        let key = i64::try_from(record.id)?;
        Ok(Item {
            name: Some(record.name.clone()),
            price: Some(record.price),
            quantity: Some(record.quantity),
            record: Some(record),
            holder: HolderRef::new(
                "Bavix\\Wallet\\Test\\Infra\\Models\\Item",
                jwallet::state::WalletKey::Integer(key),
            ),
        })
    }

    pub async fn create_materialized(fixture: MaterializedItemFixture) -> laravel::Result<Item> {
        let key = i64::try_from(fixture.id)?;
        ensure_items_table().await?;
        let record = laravel::model::create!(ItemRecord {
            id: fixture.id,
            name: fixture.name,
            price: fixture.price,
            prices: fixture.prices,
            quantity: fixture.quantity,
            created_at: fixture.created_at,
            updated_at: fixture.updated_at
        })
        .await?;
        Ok(Item {
            name: Some(record.name.clone()),
            price: Some(record.price),
            quantity: Some(record.quantity),
            record: Some(record),
            holder: HolderRef::new(
                "Bavix\\Wallet\\Test\\Infra\\Models\\Item",
                jwallet::state::WalletKey::Integer(key),
            ),
        })
    }
}

#[model(table = "testsitems")]
pub struct ItemMetaRecord {
    pub id: u64,
    pub name: String,
    pub price: i64,
    pub prices: Option<serde_json::Value>,
    pub quantity: i64,
    pub created_at: Option<Timestamp>,
    pub updated_at: Option<Timestamp>,
}

pub struct ItemMeta {
    pub record: ItemMetaRecord,
    holder: HolderRef,
}
impl ItemMeta {
    pub fn from_record(record: ItemMetaRecord) -> Self {
        let key = i64::try_from(record.id).expect("native source fixture key within PHP int range");
        Self {
            record,
            holder: HolderRef::new(
                "Bavix\\Wallet\\Test\\Infra\\Models\\ItemMeta",
                jwallet::state::WalletKey::Integer(key),
            ),
        }
    }
}
impl WalletOwner for ItemMeta {
    fn model_object(&self) -> Option<&jwallet::cast::ModelObject> {
        Some(self)
    }
    fn holder_ref(&self) -> &HolderRef {
        &self.holder
    }
}
#[async_trait::async_trait]
impl jwallet::product::Product for ItemMeta {
    fn limited(&self) -> Option<&dyn jwallet::product::ProductLimited> {
        Some(self)
    }
    async fn amount_product(
        &self,
        customer: &dyn jwallet::product::Customer,
    ) -> Result<jwallet::MinorAmount, jwallet::Error> {
        source_amount(Some(self.record.price), customer).await
    }
    fn meta_product(&self) -> Option<jwallet::Metadata> {
        let mut result = serde_json::Map::new();
        result.insert("name".into(), self.record.name.clone().into());
        result.insert("price".into(), self.record.price.into());
        Some(serde_json::Value::Object(result))
    }
}
#[async_trait::async_trait]
impl jwallet::product::ProductLimited for ItemMeta {
    async fn can_buy(
        &self,
        customer: &dyn jwallet::product::Customer,
        quantity: i64,
        force: bool,
    ) -> Result<bool, jwallet::Error> {
        let stocked = self.record.quantity >= quantity;
        if force || !stocked {
            return Ok(stocked);
        }
        source_not_purchased(customer, self).await
    }
}

pub struct ItemMetaFactory;
impl ItemMetaFactory {
    pub async fn create(name: &str, price: i64, quantity: i64) -> laravel::Result<ItemMeta> {
        ensure_items_table().await?;
        let record = laravel::model::create!(ItemMetaRecord {
            name: name.to_owned(),
            price: price,
            quantity: quantity
        })
        .await?;
        let key = i64::try_from(record.id)?;
        Ok(ItemMeta {
            record,
            holder: HolderRef::new(
                "Bavix\\Wallet\\Test\\Infra\\Models\\ItemMeta",
                jwallet::state::WalletKey::Integer(key),
            ),
        })
    }
    pub async fn create_materialized(
        fixture: MaterializedItemFixture,
    ) -> laravel::Result<ItemMeta> {
        let key = i64::try_from(fixture.id)?;
        ensure_items_table().await?;
        let record = laravel::model::create!(ItemMetaRecord {
            id: fixture.id,
            name: fixture.name,
            price: fixture.price,
            prices: fixture.prices,
            quantity: fixture.quantity,
            created_at: fixture.created_at,
            updated_at: fixture.updated_at
        })
        .await?;
        Ok(ItemMeta {
            record,
            holder: HolderRef::new(
                "Bavix\\Wallet\\Test\\Infra\\Models\\ItemMeta",
                jwallet::state::WalletKey::Integer(key),
            ),
        })
    }
}

pub(super) async fn source_amount(
    price: Option<i64>,
    customer: &dyn jwallet::product::Customer,
) -> Result<jwallet::MinorAmount, jwallet::Error> {
    let wallet = laravel::resolve::<jwallet::cast::CastService>()
        .await
        .map_err(jwallet::Error::from_framework_transport)?
        .get_wallet(customer.wallet_target(), true)
        .await?;
    let holder = super::php_wallet_key_int(wallet.holder_key());
    let amount = price
        .unwrap_or(0)
        .checked_add(holder)
        .expect("original fixture integer price result in PHP int range");
    Ok(jwallet::MinorAmount::Integer(amount))
}
pub(super) async fn source_not_purchased(
    customer: &dyn jwallet::product::Customer,
    product: &dyn jwallet::product::Product,
) -> Result<bool, jwallet::Error> {
    Ok(
        laravel::resolve::<jwallet::purchase::PurchaseQueryHandler>()
            .await
            .map_err(jwallet::Error::from_framework_transport)?
            .one(jwallet::purchase::PurchaseQuery::create(
                customer, product, false, None,
            ))
            .await?
            .is_none(),
    )
}

pub(super) async fn ensure_items_table() -> laravel::Result<()> {
    let connection = laravel::db::default_connection()?;
    if !connection.schema().has_table("testsitems").await? {
        connection
            .schema()
            .create("testsitems", |table| {
                table.id();
                table.string("name");
                table.big_integer("price");
                table.json("prices").nullable();
                table.big_integer("quantity");
                table.timestamp("created_at").nullable();
                table.timestamp("updated_at").nullable();
            })
            .await?;
    }
    Ok(())
}

#[cfg(test)]
mod replay_checks {
    use super::*;
    macro_rules! replay_case {
        ($test:ident,$factory:ident,$record:ident,$kind:literal,$wrapper_id:expr) => {
            #[laravel::test(app = crate::support::create_app)]
            async fn $test(_app: laravel::Application) {
                let fixture = MaterializedItemFixture {
                    id: 8031,
                    name: "materialized-php-domain.example".into(),
                    price: 93,
                    prices: Some(serde_json::json!({"USD": "3.00", "RUB": 200})),
                    quantity: 7,
                    created_at: Some("2010-01-28T13:00:00Z".parse().unwrap()),
                    updated_at: None,
                };
                let actual = $factory::create_materialized(fixture.clone()).await.unwrap();
                let stored = $record::find(fixture.id).await.unwrap().unwrap();
                assert_eq!(($wrapper_id)(&actual), stored.id);
                assert_eq!(actual.holder_ref().kind, $kind);
                assert!(matches!(actual.holder_ref().key, Some(jwallet::state::WalletKey::Integer(8031))));
                assert_eq!(stored.name, fixture.name);
                assert_eq!(stored.price, fixture.price);
                assert_eq!(stored.prices, fixture.prices);
                assert_eq!(stored.quantity, fixture.quantity);
                assert_eq!(stored.created_at, fixture.created_at);
                assert_eq!(stored.updated_at, None);
                assert_eq!($record::query().count().await.unwrap(), 1);
            }
        };
    }
    replay_case!(
        item_replays_real_row_and_materialized_inputs,
        ItemFactory,
        ItemRecord,
        "Bavix\\Wallet\\Test\\Infra\\Models\\Item",
        |actual: &Item| actual.record.as_ref().unwrap().id
    );
    replay_case!(
        item_meta_replays_real_row_and_materialized_inputs,
        ItemMetaFactory,
        ItemMetaRecord,
        "Bavix\\Wallet\\Test\\Infra\\Models\\ItemMeta",
        |actual: &ItemMeta| actual.record.id
    );
}

#[cfg(test)]
mod policy_checks {
    use super::*;
    use jwallet::product::{Product, ProductLimited};
    #[laravel::test(app=crate::support::create_app)]
    async fn explicit_factories_use_real_auto_keys_and_supplied_inputs(_app: laravel::Application) {
        let first = ItemFactory::create("source-item.example", 37, 4)
            .await
            .unwrap();
        let second = ItemMetaFactory::create("source-meta.example", 82, 9)
            .await
            .unwrap();
        let one = first.record.as_ref().unwrap();
        assert_ne!(one.id, second.record.id);
        assert_eq!(
            (one.name.as_str(), one.price, one.quantity),
            ("source-item.example", 37, 4)
        );
        assert_eq!(
            (
                second.record.name.as_str(),
                second.record.price,
                second.record.quantity
            ),
            ("source-meta.example", 82, 9)
        );
        assert_eq!(ItemRecord::query().count().await.unwrap(), 2);
        assert!(one.created_at.is_some());
        assert!(second.record.updated_at.is_some());
        assert_eq!(first.meta_product(), None);
        let meta = second.meta_product().unwrap();
        let entries: Vec<_> = meta.as_object().unwrap().keys().cloned().collect();
        assert_eq!(entries, vec!["name", "price"]);
        assert_eq!(meta["name"], "source-meta.example");
        assert_eq!(meta["price"], 82);
    }
    macro_rules! stock_case {
        ($name:ident,$factory:ident) => {
            #[laravel::test(app=crate::support::create_app)]
            async fn $name(_app: laravel::Application) {
                let buyer = crate::support::buyers::BuyerFactory::create()
                    .await
                    .unwrap();
                let item = $factory::create_materialized(MaterializedItemFixture {
                    id: 68,
                    name: "real-stock.example".into(),
                    price: 13,
                    prices: None,
                    quantity: 4,
                    created_at: None,
                    updated_at: None,
                })
                .await
                .unwrap();
                assert!(item.can_buy(&buyer, 4, true).await.unwrap());
                assert!(!item.can_buy(&buyer, 5, true).await.unwrap());
                assert!(!item.can_buy(&buyer, 5, false).await.unwrap());
            }
        };
    }
    stock_case!(
        item_stock_short_circuits_actual_unimplemented_purchase_dependency,
        ItemFactory
    );
    stock_case!(
        item_meta_stock_short_circuits_actual_unimplemented_purchase_dependency,
        ItemMetaFactory
    );
}

pub use super::item_policies::{ItemMultiPrice, ItemWallet, PriceNotSetException};
