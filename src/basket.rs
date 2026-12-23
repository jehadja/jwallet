//! Ordered DTOs with retained fields and lazy traversal of actual product references.
use crate::{Metadata, MinorAmount, models::WalletTarget, product::Product};
use std::sync::Arc;

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum BasketKey {
    Integer(i64),
    Text(String),
}

pub trait ItemDtoContract: Send + Sync {
    fn get_items(&self) -> Result<Vec<&dyn Product>, crate::Error>;
    fn count(&self) -> i64;
    fn product(&self) -> &dyn Product;
    fn price_per_item(&self) -> Option<MinorAmount>;
    fn receiving(&self) -> Option<&WalletTarget<'_>>;
}

pub struct ItemDto<'a> {
    product: &'a dyn Product,
    quantity: i64,
    price_per_item: Option<MinorAmount>,
    receiving: Option<WalletTarget<'a>>,
}
impl<'a> ItemDto<'a> {
    pub fn new(
        product: &'a dyn Product,
        quantity: i64,
        price_per_item: Option<MinorAmount>,
        receiving: Option<WalletTarget<'a>>,
    ) -> Self {
        Self {
            product,
            quantity,
            price_per_item,
            receiving,
        }
    }
}
impl<'a> ItemDto<'a> {
    pub(crate) fn borrowed_items(&self) -> Result<Vec<&'a dyn Product>, crate::Error> {
        let quantity = usize::try_from(self.quantity).map_err(|_| {
            crate::Error::from_parts(
                crate::ErrorKind::InvalidQuantity,
                "Item quantity must be nonnegative and fit this platform",
                "0",
                crate::ErrorOrigin::External,
                None,
            )
        })?;
        let mut products = Vec::new();
        products
            .try_reserve_exact(quantity)
            .map_err(|error| crate::Error::infrastructure(error.into()))?;
        products.resize(quantity, self.product);
        Ok(products)
    }
}
impl ItemDtoContract for ItemDto<'_> {
    fn get_items(&self) -> Result<Vec<&dyn Product>, crate::Error> {
        self.borrowed_items()
    }
    fn count(&self) -> i64 {
        self.quantity
    }
    fn product(&self) -> &dyn Product {
        self.product
    }
    fn price_per_item(&self) -> Option<MinorAmount> {
        self.price_per_item.clone()
    }
    fn receiving(&self) -> Option<&WalletTarget<'_>> {
        self.receiving.as_ref()
    }
}

pub type BasketItems<'a> = Vec<(BasketKey, Arc<dyn ItemDtoContract + 'a>)>;

pub struct BasketDto<'a> {
    items: BasketItems<'a>,
    meta: Metadata,
    extra: Option<Metadata>,
}
impl<'a> BasketDto<'a> {
    pub fn new(items: BasketItems<'a>, meta: Metadata, extra: Option<Metadata>) -> Self {
        Self { items, meta, extra }
    }
    pub fn meta(&self) -> Metadata {
        self.meta.clone()
    }
    pub fn extra(&self) -> Option<Metadata> {
        self.extra.clone()
    }
    pub fn count(&self) -> i64 {
        // Nonzero-sized entries bound Vec length by isize::MAX allocation bytes.
        i64::try_from(self.items.len()).expect("basket entry length fits the source int64")
    }
    pub fn items(&self) -> BasketItems<'a> {
        self.items.clone()
    }
}

/// Object-safe source BasketDtoInterface, distinct from concrete DTO construction.
pub trait BasketContract: Send + Sync {
    fn count(&self) -> i64;
    fn total(&self) -> Result<i64, crate::Error>;
    fn meta(&self) -> Metadata;
    fn extra(&self) -> Option<Metadata>;
    fn items(&self) -> BasketItems<'_>;
    fn cursor(&self) -> Box<dyn Iterator<Item = Result<&dyn Product, crate::Error>> + '_>;
}
impl BasketContract for BasketDto<'_> {
    fn count(&self) -> i64 {
        BasketDto::count(self)
    }
    fn total(&self) -> Result<i64, crate::Error> {
        self.cursor().try_fold(0_i64, |quantity, product| {
            product?;
            quantity.checked_add(1).ok_or_else(|| {
                crate::Error::from_parts(
                    crate::ErrorKind::InvalidQuantity,
                    "Expanded basket quantity exceeds the supported integer range",
                    "0",
                    crate::ErrorOrigin::External,
                    None,
                )
            })
        })
    }
    fn meta(&self) -> Metadata {
        BasketDto::meta(self)
    }
    fn extra(&self) -> Option<Metadata> {
        BasketDto::extra(self)
    }
    fn items(&self) -> BasketItems<'_> {
        BasketDto::items(self)
    }
    fn cursor(&self) -> Box<dyn Iterator<Item = Result<&dyn Product, crate::Error>> + '_> {
        let mut entries = self.items.iter();
        let mut products = Vec::new().into_iter();
        let mut failed = false;
        Box::new(std::iter::from_fn(move || {
            if failed {
                return None;
            }
            loop {
                if let Some(product) = products.next() {
                    return Some(Ok(product));
                }
                let (_, entry) = entries.next()?;
                match entry.get_items() {
                    Ok(expanded) => products = expanded.into_iter(),
                    Err(error) => {
                        failed = true;
                        return Some(Err(error));
                    }
                }
            }
        }))
    }
}

/// Configurable availability is evaluated for the original basket and customer.
#[async_trait::async_trait]
pub trait AvailabilityPolicy: Send + Sync {
    async fn availability(
        &self,
        customer: &dyn crate::product::Customer,
        basket: &dyn BasketContract,
        force: bool,
    ) -> Result<bool, crate::Error>;
}
#[derive(Default)]
pub struct BasketService;
#[async_trait::async_trait]
impl AvailabilityPolicy for BasketService {
    async fn availability(
        &self,
        customer: &dyn crate::product::Customer,
        basket: &dyn BasketContract,
        force: bool,
    ) -> Result<bool, crate::Error> {
        for (_, entry) in basket.items() {
            if let Some(limited) = entry.product().limited()
                && !limited.can_buy(customer, entry.count(), force).await?
            {
                return Ok(false);
            }
        }
        Ok(true)
    }
}
