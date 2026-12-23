//! Persistent cart builders preserve borrowed products and source grouping/price policies.
use crate::{
    Error, Metadata, MinorAmount,
    basket::{BasketContract, BasketDto, BasketKey, ItemDto, ItemDtoContract},
    cast::WalletCast,
    math::MathOperations,
    models::WalletTarget,
    product::{Customer, Product},
};
use std::{any::TypeId, sync::Arc};
pub trait CartContract: Send + Sync {
    fn get_basket(&self) -> Result<Box<dyn BasketContract + '_>, Error>;
}
#[derive(Clone, Eq, PartialEq)]
struct ProductId {
    kind: TypeId,
    key: String,
}
impl ProductId {
    fn of(product: &dyn Product, cast: &dyn WalletCast) -> Result<Self, Error> {
        let model = cast.get_model(crate::cast::ModelInput::product(product))?;
        let key = match model.key()? {
            Some(crate::state::WalletKey::Integer(n)) => n.to_string(),
            Some(crate::state::WalletKey::Text(s)) => s,
            None => String::new(),
        };
        Ok(Self {
            kind: product.type_id(),
            key,
        })
    }
}
#[derive(Clone)]
struct Group<'a> {
    id: ProductId,
    entries: Vec<Arc<ItemDto<'a>>>,
}
#[derive(Clone)]
pub struct Cart<'a> {
    cast: Arc<dyn WalletCast>,
    math: Arc<dyn MathOperations>,
    groups: Vec<Group<'a>>,
    meta: Metadata,
    extra: Option<Metadata>,
}
impl<'a> Cart<'a> {
    pub fn new(cast: Arc<dyn WalletCast>, math: Arc<dyn MathOperations>) -> Self {
        Self {
            cast,
            math,
            groups: vec![],
            meta: serde_json::json!([]),
            extra: None,
        }
    }
    pub fn with_item<'b>(
        &self,
        product: &'b dyn Product,
        quantity: i64,
        price_per_item: Option<MinorAmount>,
        receiving: Option<WalletTarget<'b>>,
    ) -> Result<Cart<'b>, Error>
    where
        'a: 'b,
    {
        let mut cart: Cart<'b> = self.clone();
        cart.push(product, quantity, price_per_item, receiving)?;
        Ok(cart)
    }
    fn push(
        &mut self,
        product: &'a dyn Product,
        quantity: i64,
        price: Option<MinorAmount>,
        receiving: Option<WalletTarget<'a>>,
    ) -> Result<(), Error> {
        let id = ProductId::of(product, self.cast.as_ref())?;
        let entry = Arc::new(ItemDto::new(product, quantity, price, receiving));
        if let Some(group) = self.groups.iter_mut().find(|group| group.id == id) {
            group.entries.push(entry);
        } else {
            self.groups.push(Group {
                id,
                entries: vec![entry],
            });
        }
        Ok(())
    }
    pub fn with_items<'b>(&self, products: Vec<&'b dyn Product>) -> Result<Cart<'b>, Error>
    where
        'a: 'b,
    {
        let mut cart: Cart<'b> = self.clone();
        for product in products {
            cart.push(product, 1, None, None)?;
        }
        Ok(cart)
    }
    pub fn with_meta(&self, meta: Metadata) -> Result<Self, Error> {
        let mut cart = self.clone();
        cart.meta = meta;
        Ok(cart)
    }
    pub fn with_extra(&self, extra: Metadata) -> Result<Self, Error> {
        let mut cart = self.clone();
        cart.extra = Some(extra);
        Ok(cart)
    }
    pub fn get_meta(&self) -> Metadata {
        self.meta.clone()
    }
    pub fn get_extra(&self) -> Option<Metadata> {
        self.extra.clone()
    }
    pub fn get_items(&self) -> Result<Vec<&'a dyn Product>, Error> {
        let mut products = vec![];
        for group in &self.groups {
            for entry in &group.entries {
                products.extend(entry.borrowed_items()?);
            }
        }
        Ok(products)
    }
    pub async fn get_total(&self, customer: &dyn Customer) -> Result<String, Error> {
        let mut total = "0".to_owned();
        for group in &self.groups {
            let mut cached_price = None;
            for entry in &group.entries {
                let price = match entry.price_per_item() {
                    Some(price) => price,
                    None => {
                        // The policy callback still runs for each implicit-price entry; the first
                        // successful value for this product identity supplies the group's price.
                        let price = entry.product().amount_product(customer).await?;
                        cached_price.get_or_insert(price).clone()
                    }
                };
                let subtotal = self.math.mul(entry.count().into(), price.into(), None)?;
                total = self.math.add(total.into(), subtotal.into(), None)?;
            }
        }
        Ok(total)
    }
    pub fn count(&self) -> i64 {
        i64::try_from(self.groups.len()).expect("allocated cart group count fits signed range")
    }
    pub fn get_quantity(&self, product: &dyn Product) -> Result<i64, Error> {
        let id = ProductId::of(product, self.cast.as_ref())?;
        Ok(self
            .groups
            .iter()
            .find(|group| group.id == id)
            .map_or(0, |group| {
                group.entries.iter().fold(0_i64, |quantity, entry| {
                    quantity
                        .checked_add(entry.count())
                        .expect("cart quantity exceeds signed range")
                })
            }))
    }
    pub fn get_basket_dto(&self) -> Result<BasketDto<'a>, Error> {
        let mut items = vec![];
        for group in &self.groups {
            for entry in &group.entries {
                items.push((
                    BasketKey::Integer(
                        i64::try_from(items.len())
                            .expect("allocated cart entry count fits signed range"),
                    ),
                    entry.clone() as Arc<dyn ItemDtoContract + 'a>,
                ));
            }
        }
        if items.is_empty() {
            return Err(Error::from_parts(
                crate::ErrorKind::CartEmpty,
                "Cart is empty",
                "128",
                crate::ErrorOrigin::Package,
                None,
            ));
        }
        Ok(BasketDto::new(items, self.meta.clone(), self.extra.clone()))
    }
    /// Configured service used for each product's live model identity.
    pub fn cast(&self) -> &Arc<dyn WalletCast> {
        &self.cast
    }
}
impl CartContract for Cart<'_> {
    fn get_basket(&self) -> Result<Box<dyn BasketContract + '_>, Error> {
        Ok(Box::new(self.get_basket_dto()?))
    }
}
