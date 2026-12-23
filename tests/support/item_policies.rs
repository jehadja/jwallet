//! Distinct source product models sharing the actual items table, not wallet answers.
use super::items::{
    MaterializedItemFixture, ensure_items_table, source_amount, source_not_purchased,
};
use jwallet::{
    Error, Metadata, MinorAmount,
    models::{HolderRef, WalletOwner},
    product::{Customer, Discount, Product, ProductLimited, ScalarNumber, Taxable},
    state::WalletKey,
};
use laravel::{model::model, time::Timestamp};

macro_rules! standalone_factory {
    ($model:ident,$record:ident,$kind:literal,yes) => {
        pub async fn create(name: &str, price: i64, quantity: i64) -> laravel::Result<$model> {
            ensure_items_table().await?;
            let record = laravel::model::create!($record {
                name: name.to_owned(),
                price: price,
                quantity: quantity
            })
            .await?;
            let key = i64::try_from(record.id)?;
            Ok($model {
                record,
                holder: HolderRef::new($kind, WalletKey::Integer(key)),
            })
        }
    };
    ($model:ident,$record:ident,$kind:literal,no) => {};
}
macro_rules! fixture {
    ($model:ident,$record:ident,$factory:ident,$kind:literal,{$($hooks:tt)*}) => {
        fixture!($model,$record,$factory,$kind,{$($hooks)*},standard_amount);
    };
    ($model:ident,$record:ident,$factory:ident,$kind:literal,{$($hooks:tt)*},$amount:path) => {
        fixture!($model,$record,$factory,$kind,{$($hooks)*},$amount,yes);
    };
    ($model:ident,$record:ident,$factory:ident,$kind:literal,{$($hooks:tt)*},$amount:path,$standalone:ident) => {
        #[model(table="testsitems")]
        pub struct $record {
            pub id:u64,pub name:String,pub price:i64,pub prices:Option<serde_json::Value>,pub quantity:i64,pub created_at:Option<Timestamp>,pub updated_at:Option<Timestamp>,
        }
        impl HasPrice for $record {fn price(&self)->i64 {self.price}}
        pub struct $model {pub record:$record,holder:HolderRef}
        impl $model { pub fn from_record(record:$record)->Self {let key=i64::try_from(record.id).expect("native source fixture key within PHP int range"); Self{record,holder:HolderRef::new($kind,WalletKey::Integer(key))}} }
        impl WalletOwner for $model {
            fn model_object(&self) -> Option<&jwallet::cast::ModelObject> { Some(self) }
            fn holder_ref(&self)->&HolderRef {&self.holder}
            $($hooks)*
        }
        #[async_trait::async_trait]
        impl Product for $model {
            fn limited(&self)->Option<&dyn ProductLimited>{Some(self)}
            async fn amount_product(&self,customer:&dyn Customer)->Result<MinorAmount,Error> {$amount(&self.record,customer).await}
            fn meta_product(&self)->Option<Metadata> {None}
        }
        #[async_trait::async_trait]
        impl ProductLimited for $model {
            async fn can_buy(&self,customer:&dyn Customer,quantity:i64,force:bool)->Result<bool,Error> {
                let stocked=self.record.quantity>=quantity;
                if force || !stocked {return Ok(stocked);}
                source_not_purchased(customer,self).await
            }
        }
        pub struct $factory;
        impl $factory {
            standalone_factory!($model,$record,$kind,$standalone);
            pub async fn create_materialized(fixture:MaterializedItemFixture)->laravel::Result<$model> {
                let key=i64::try_from(fixture.id)?;
                ensure_items_table().await?;
                let record=laravel::model::create!($record{id:fixture.id,name:fixture.name,price:fixture.price,prices:fixture.prices,quantity:fixture.quantity,created_at:fixture.created_at,updated_at:fixture.updated_at}).await?;
                Ok($model{record,holder:HolderRef::new($kind,WalletKey::Integer(key))})
            }
        }
    };
}
fixture!(
    ItemDiscount,
    ItemDiscountRecord,
    ItemDiscountFactory,
    "Bavix\\Wallet\\Test\\Infra\\Models\\ItemDiscount",
    {
        fn discount(&self) -> Option<&dyn Discount> {
            Some(self)
        }
    }
);
fixture!(
    ItemTax,
    ItemTaxRecord,
    ItemTaxFactory,
    "Bavix\\Wallet\\Test\\Infra\\Models\\ItemTax",
    {
        fn taxable(&self) -> Option<&dyn Taxable> {
            Some(self)
        }
    }
);
fixture!(
    ItemDiscountTax,
    ItemDiscountTaxRecord,
    ItemDiscountTaxFactory,
    "Bavix\\Wallet\\Test\\Infra\\Models\\ItemDiscountTax",
    {
        fn discount(&self) -> Option<&dyn Discount> {
            Some(self)
        }
        fn taxable(&self) -> Option<&dyn Taxable> {
            Some(self)
        }
    }
);
macro_rules! discount {
    ($model:ident) => {
        #[async_trait::async_trait]
        impl Discount for $model {
            async fn personal_discount(
                &self,
                customer: &dyn Customer,
            ) -> Result<ScalarNumber, Error> {
                let wallet = laravel::resolve::<jwallet::cast::CastService>()
                    .await
                    .map_err(Error::from_framework_transport)?
                    .get_wallet(customer.wallet_target(), true)
                    .await?;
                Ok(ScalarNumber::Integer(super::php_wallet_key_int(
                    wallet.holder_key(),
                )))
            }
        }
    };
}
discount!(ItemDiscount);
discount!(ItemDiscountTax);
macro_rules! tax {
    ($model:ident) => {
        #[async_trait::async_trait]
        impl Taxable for $model {
            async fn fee_percent(&self) -> Result<ScalarNumber, Error> {
                Ok(ScalarNumber::LegacyFloat(7.5))
            }
        }
    };
}
tax!(ItemTax);
tax!(ItemDiscountTax);

#[cfg(test)]
mod checks {
    use super::*;
    macro_rules! check {
        ($test:ident,$factory:ident,$record:ident,$kind:literal,$discount:literal,$tax:literal) => {
            #[laravel::test(app=crate::support::create_app)]
            async fn $test(_app: laravel::Application) {
                let first = $factory::create("source-variant.example", 211, 12)
                    .await
                    .unwrap();
                let replay = $factory::create_materialized(MaterializedItemFixture {
                    id: 8044,
                    name: "materialized-variant.example".into(),
                    price: 317,
                    prices: None,
                    quantity: 17,
                    created_at: Some("2010-01-28T13:00:00Z".parse().unwrap()),
                    updated_at: None,
                })
                .await
                .unwrap();
                assert_ne!(first.record.id, replay.record.id);
                assert_eq!(replay.holder_ref().kind, $kind);
                assert_eq!(replay.record.name, "materialized-variant.example");
                assert_eq!((replay.record.price, replay.record.quantity), (317, 17));
                assert_eq!(replay.record.updated_at, None);
                assert!(replay.record.created_at.is_some());
                assert_eq!($record::query().count().await.unwrap(), 2);
                assert_eq!(replay.discount().is_some(), $discount);
                assert_eq!(replay.taxable().is_some(), $tax);
                assert!(replay.customer().is_none());
                if let Some(tax) = replay.taxable() {
                    assert_eq!(
                        tax.fee_percent().await.unwrap(),
                        ScalarNumber::LegacyFloat(7.5)
                    );
                }
                let buyer = crate::support::buyers::BuyerFactory::create()
                    .await
                    .unwrap();
                assert!(replay.can_buy(&buyer, 17, true).await.unwrap());
                assert!(!replay.can_buy(&buyer, 18, false).await.unwrap());
                assert_eq!(replay.meta_product(), None);
            }
        };
    }
    check!(
        discount_is_real_distinct_model_with_discount_only,
        ItemDiscountFactory,
        ItemDiscountRecord,
        "Bavix\\Wallet\\Test\\Infra\\Models\\ItemDiscount",
        true,
        false
    );
    check!(
        tax_is_real_distinct_model_with_float_fee,
        ItemTaxFactory,
        ItemTaxRecord,
        "Bavix\\Wallet\\Test\\Infra\\Models\\ItemTax",
        false,
        true
    );
    check!(
        discount_tax_retains_both_original_capabilities,
        ItemDiscountTaxFactory,
        ItemDiscountTaxRecord,
        "Bavix\\Wallet\\Test\\Infra\\Models\\ItemDiscountTax",
        true,
        true
    );
}

fixture!(
    ItemMinTax,
    ItemMinTaxRecord,
    ItemMinTaxFactory,
    "Bavix\\Wallet\\Test\\Infra\\Models\\ItemMinTax",
    {
        fn minimal_taxable(&self) -> Option<&dyn jwallet::product::MinimalTaxable> {
            Some(self)
        }
    }
);
fixture!(
    ItemMaxTax,
    ItemMaxTaxRecord,
    ItemMaxTaxFactory,
    "Bavix\\Wallet\\Test\\Infra\\Models\\ItemMaxTax",
    {
        fn maximal_taxable(&self) -> Option<&dyn jwallet::product::MaximalTaxable> {
            Some(self)
        }
    }
);
fixture!(
    ItemMerchantFeeDeductible,
    ItemMerchantFeeDeductibleRecord,
    ItemMerchantFeeDeductibleFactory,
    "Bavix\\Wallet\\Test\\Infra\\Models\\ItemMerchantFeeDeductible",
    {
        fn merchant_fee_deductible(&self) -> Option<&dyn jwallet::product::MerchantFeeDeductible> {
            Some(self)
        }
    }
);
macro_rules! percentage_policy {
    ($model:ident,$fee:literal) => {
        #[async_trait::async_trait]
        impl Taxable for $model {
            async fn fee_percent(&self) -> Result<ScalarNumber, Error> {
                Ok(ScalarNumber::LegacyFloat($fee))
            }
        }
    };
}
percentage_policy!(ItemMinTax, 3.0);
percentage_policy!(ItemMaxTax, 3.0);
percentage_policy!(ItemMerchantFeeDeductible, 5.0);
#[async_trait::async_trait]
impl jwallet::product::MinimalTaxable for ItemMinTax {
    async fn minimal_fee(&self) -> Result<ScalarNumber, Error> {
        Ok(ScalarNumber::Integer(90))
    }
}
#[async_trait::async_trait]
impl jwallet::product::MaximalTaxable for ItemMaxTax {
    async fn maximal_fee(&self) -> Result<ScalarNumber, Error> {
        Ok(ScalarNumber::Integer(300))
    }
}
impl jwallet::product::MerchantFeeDeductible for ItemMerchantFeeDeductible {}

#[cfg(test)]
mod bounded_checks {
    use super::*;
    macro_rules! bounded {
        ($test:ident,$factory:ident,$record:ident,$fee:literal,$minimum:expr,$maximum:expr,$merchant:literal) => {
            #[laravel::test(app=crate::support::create_app)]
            async fn $test(_app: laravel::Application) {
                let actual = $factory::create("source-bounded.example", 411, 13)
                    .await
                    .unwrap();
                assert_eq!(
                    actual.taxable().unwrap().fee_percent().await.unwrap(),
                    ScalarNumber::LegacyFloat($fee)
                );
                let minimum = if let Some(value) = actual.minimal_taxable() {
                    Some(value.minimal_fee().await.unwrap())
                } else {
                    None
                };
                let maximum = if let Some(value) = actual.maximal_taxable() {
                    Some(value.maximal_fee().await.unwrap())
                } else {
                    None
                };
                assert_eq!(minimum, $minimum);
                assert_eq!(maximum, $maximum);
                assert_eq!(actual.merchant_fee_deductible().is_some(), $merchant);
                assert!(actual.discount().is_none());
                assert!(actual.customer().is_none());
                let replay = $factory::create_materialized(MaterializedItemFixture {
                    id: 8066,
                    name: "bounded-replay.example".into(),
                    price: 521,
                    prices: None,
                    quantity: 19,
                    created_at: None,
                    updated_at: None,
                })
                .await
                .unwrap();
                assert_eq!(
                    (
                        replay.record.id,
                        replay.record.price,
                        replay.record.quantity
                    ),
                    (8066, 521, 19)
                );
                assert_eq!($record::query().count().await.unwrap(), 2);
            }
        };
    }
    bounded!(
        minimum_retains_float_percent_integer_limit_and_actual_row,
        ItemMinTaxFactory,
        ItemMinTaxRecord,
        3.0,
        Some(ScalarNumber::Integer(90)),
        None,
        false
    );
    bounded!(
        maximum_retains_float_percent_integer_limit_and_actual_row,
        ItemMaxTaxFactory,
        ItemMaxTaxRecord,
        3.0,
        None,
        Some(ScalarNumber::Integer(300)),
        false
    );
    bounded!(
        merchant_retains_actual_fee_capability_and_native_float,
        ItemMerchantFeeDeductibleFactory,
        ItemMerchantFeeDeductibleRecord,
        5.0,
        None,
        None,
        true
    );
}

trait HasPrice: Send + Sync {
    fn price(&self) -> i64;
}
async fn standard_amount<R: HasPrice>(
    record: &R,
    customer: &dyn Customer,
) -> Result<MinorAmount, Error> {
    source_amount(Some(record.price()), customer).await
}
fixture!(
    ItemWallet,
    ItemWalletRecord,
    ItemWalletFactory,
    "Bavix\\Wallet\\Test\\Infra\\Models\\ItemWallet",
    {},
    standard_amount,
    no
);
fixture!(
    ItemMultiPrice,
    ItemMultiPriceRecord,
    ItemMultiPriceFactory,
    "Bavix\\Wallet\\Test\\Infra\\Models\\ItemMultiPrice",
    {},
    multi_price_amount,
    no
);
#[derive(Debug)]
pub struct PriceNotSetException {
    pub message: String,
}
impl std::fmt::Display for PriceNotSetException {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}
impl std::error::Error for PriceNotSetException {}
impl jwallet::PackageException for PriceNotSetException {
    fn identity(&self) -> &'static str {
        "Bavix\\Wallet\\Test\\Infra\\Exceptions\\PriceNotSetException"
    }
    fn code(&self) -> &str {
        "0"
    }
}
async fn multi_price_amount(
    record: &ItemMultiPriceRecord,
    customer: &dyn Customer,
) -> Result<MinorAmount, Error> {
    let wallet = laravel::resolve::<jwallet::cast::CastService>()
        .await
        .map_err(Error::from_framework_transport)?
        .get_wallet(customer.wallet_target(), true)
        .await?;
    let prices = record
        .prices
        .as_ref()
        .and_then(serde_json::Value::as_object)
        .expect("source prices array required");
    if prices.contains_key(&wallet.currency()) {
        let currency = wallet.currency();
        return Ok(MinorAmount::Integer(
            prices
                .get(&currency)
                .and_then(serde_json::Value::as_i64)
                .expect("source price callback returns native integer"),
        ));
    }
    Err(Error::from_package(PriceNotSetException {
        message: format!("Price not set for {} currency", wallet.currency()),
    }))
}
