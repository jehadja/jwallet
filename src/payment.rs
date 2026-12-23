//! Atomic product payments, cart settlement and purchase refunds.
use crate::{
    Error,
    cart::CartContract,
    models::Transfer,
    product::{Customer, Product},
};
use std::sync::Arc;

/// Source cart results preserve transfer UUID keys and insertion order.
pub type PaymentTransfers = Vec<(String, Arc<Transfer>)>;

#[derive(Default)]
pub struct PaymentService;
impl PaymentService {
    pub async fn pay_free(
        &self,
        _customer: &dyn Customer,
        _product: &dyn Product,
    ) -> Result<Arc<Transfer>, Error> {
        let cart = single_cart(_product).await?;
        self.pay_free_cart(_customer, &cart)
            .await?
            .into_iter()
            .next()
            .map(|(_, transfer)| transfer)
            .ok_or_else(|| Error::runtime("Empty payment result"))
    }
    pub async fn safe_pay(
        &self,
        _customer: &dyn Customer,
        _product: &dyn Product,
        _force: bool,
    ) -> Result<Option<Arc<Transfer>>, Error> {
        let cart = single_cart(_product).await?;
        Ok(self
            .safe_pay_cart(_customer, &cart, _force)
            .await?
            .into_iter()
            .next()
            .map(|(_, transfer)| transfer))
    }

    pub async fn pay(
        &self,
        _customer: &dyn Customer,
        _product: &dyn Product,
        _force: bool,
    ) -> Result<Arc<Transfer>, Error> {
        let cart = single_cart(_product).await?;
        self.pay_cart(_customer, &cart, _force)
            .await?
            .into_iter()
            .next()
            .map(|(_, transfer)| transfer)
            .ok_or_else(|| Error::runtime("Empty payment result"))
    }
    pub async fn force_pay(
        &self,
        _customer: &dyn Customer,
        _product: &dyn Product,
    ) -> Result<Arc<Transfer>, Error> {
        self.pay(_customer, _product, true).await
    }
    pub async fn safe_refund(
        &self,
        _customer: &dyn Customer,
        _product: &dyn Product,
        _force: bool,
        _gifts: bool,
    ) -> Result<bool, Error> {
        let cart = single_cart(_product).await?;
        self.safe_refund_cart(_customer, &cart, _force, _gifts)
            .await
    }

    pub async fn refund(
        &self,
        _customer: &dyn Customer,
        _product: &dyn Product,
        _force: bool,
        _gifts: bool,
    ) -> Result<bool, Error> {
        let cart = single_cart(_product).await?;
        self.refund_cart(_customer, &cart, _force, _gifts).await
    }
    pub async fn force_refund(
        &self,
        _customer: &dyn Customer,
        _product: &dyn Product,
        _gifts: bool,
    ) -> Result<bool, Error> {
        self.refund(_customer, _product, true, _gifts).await
    }
    pub async fn safe_refund_gift(
        &self,
        _customer: &dyn Customer,
        _product: &dyn Product,
        _force: bool,
    ) -> Result<bool, Error> {
        self.safe_refund(_customer, _product, _force, true).await
    }
    pub async fn refund_gift(
        &self,
        _customer: &dyn Customer,
        _product: &dyn Product,
        _force: bool,
    ) -> Result<bool, Error> {
        self.refund(_customer, _product, _force, true).await
    }
    pub async fn force_refund_gift(
        &self,
        _customer: &dyn Customer,
        _product: &dyn Product,
    ) -> Result<bool, Error> {
        self.refund(_customer, _product, true, true).await
    }
    pub async fn pay_free_cart(
        &self,
        _customer: &dyn Customer,
        _cart: &dyn CartContract,
    ) -> Result<PaymentTransfers, Error> {
        self.settle(_customer, _cart, false, true).await
    }
    pub async fn safe_pay_cart(
        &self,
        _customer: &dyn Customer,
        _cart: &dyn CartContract,
        _force: bool,
    ) -> Result<PaymentTransfers, Error> {
        match self.pay_cart(_customer, _cart, _force).await {
            Ok(transfers) => Ok(transfers),
            Err(error) if error.can_suppress() => Ok(vec![]),
            Err(error) => Err(error),
        }
    }
    pub async fn pay_cart(
        &self,
        _customer: &dyn Customer,
        _cart: &dyn CartContract,
        _force: bool,
    ) -> Result<PaymentTransfers, Error> {
        self.settle(_customer, _cart, _force, false).await
    }
    pub async fn force_pay_cart(
        &self,
        _customer: &dyn Customer,
        _cart: &dyn CartContract,
    ) -> Result<PaymentTransfers, Error> {
        self.pay_cart(_customer, _cart, true).await
    }
    pub async fn safe_refund_cart(
        &self,
        _customer: &dyn Customer,
        _cart: &dyn CartContract,
        _force: bool,
        _gifts: bool,
    ) -> Result<bool, Error> {
        match self.refund_cart(_customer, _cart, _force, _gifts).await {
            Ok(value) => Ok(value),
            Err(error) if error.can_suppress() => Ok(false),
            Err(error) => Err(error),
        }
    }
    pub async fn refund_cart(
        &self,
        _customer: &dyn Customer,
        _cart: &dyn CartContract,
        _force: bool,
        _gifts: bool,
    ) -> Result<bool, Error> {
        let basket = _cart.get_basket()?;
        Box::pin(self.reverse(_customer, basket.as_ref(), _force, _gifts)).await
    }
    pub async fn force_refund_cart(
        &self,
        _customer: &dyn Customer,
        _cart: &dyn CartContract,
        _gifts: bool,
    ) -> Result<bool, Error> {
        self.refund_cart(_customer, _cart, true, _gifts).await
    }
    pub async fn safe_refund_gift_cart(
        &self,
        _customer: &dyn Customer,
        _cart: &dyn CartContract,
        _force: bool,
    ) -> Result<bool, Error> {
        self.safe_refund_cart(_customer, _cart, _force, true).await
    }
    pub async fn refund_gift_cart(
        &self,
        _customer: &dyn Customer,
        _cart: &dyn CartContract,
        _force: bool,
    ) -> Result<bool, Error> {
        self.refund_cart(_customer, _cart, _force, true).await
    }
    pub async fn force_refund_gift_cart(
        &self,
        _customer: &dyn Customer,
        _cart: &dyn CartContract,
    ) -> Result<bool, Error> {
        self.refund_cart(_customer, _cart, true, true).await
    }
}

async fn single_cart(product: &dyn Product) -> Result<crate::cart::Cart<'_>, Error> {
    let cast = laravel::resolve::<dyn crate::cast::WalletCast>()
        .await
        .map_err(Error::from_framework_transport)?;
    let math = laravel::resolve::<dyn crate::math::MathOperations>()
        .await
        .map_err(Error::from_framework_transport)?;
    crate::cart::Cart::new(cast.into(), math.into()).with_item(product, 1, None, None)
}
impl PaymentService {
    async fn settle(
        &self,
        customer: &dyn Customer,
        cart: &dyn CartContract,
        force: bool,
        free: bool,
    ) -> Result<PaymentTransfers, Error> {
        Box::pin(self.settle_inner(customer, cart, force, free)).await
    }
    async fn settle_inner(
        &self,
        customer: &dyn Customer,
        cart: &dyn CartContract,
        force: bool,
        free: bool,
    ) -> Result<PaymentTransfers, Error> {
        let atomic = laravel::resolve::<crate::atomic::AtomicService>()
            .await
            .map_err(Error::from_framework_transport)?;
        let cast = laravel::resolve::<dyn crate::cast::WalletCast>()
            .await
            .map_err(Error::from_framework_transport)?;
        let wallet = laravel::resolve::<crate::wallet::WalletService>()
            .await
            .map_err(Error::from_framework_transport)?;
        let eager = laravel::resolve::<dyn crate::eager::EagerLoader>()
            .await
            .map_err(Error::from_framework_transport)?;
        let availability = laravel::resolve::<dyn crate::basket::AvailabilityPolicy>()
            .await
            .map_err(Error::from_framework_transport)?;
        atomic
            .block(customer.wallet_target(), async || {
                let basket = cart.get_basket()?;
                eager.load_wallets(customer, basket.as_ref()).await?;
                if !availability
                    .availability(customer, basket.as_ref(), if free { false } else { force })
                    .await?
                {
                    return Err(Error::from_parts(
                        crate::ErrorKind::ProductEnded,
                        wallet.translate("wallet::errors.product_stock")?,
                        "32",
                        crate::ErrorOrigin::Package,
                        None,
                    ));
                }
                if free {
                    wallet
                        .check_potential_for(customer.wallet_target(), "0", true)
                        .await?;
                }
                let priced_basket = if free { None } else { Some(cart.get_basket()?) };
                let items = priced_basket.as_deref().unwrap_or(basket.as_ref()).items();
                let mut prices: std::collections::HashMap<_, crate::MinorAmount> =
                    std::collections::HashMap::new();
                let mut prepared = Vec::new();
                for (_, entry) in items {
                    for product in entry.get_items()? {
                        let price = if free {
                            crate::MinorAmount::Integer(0)
                        } else {
                            let live_key = cast
                                .get_model(crate::cast::ModelInput::product(product))?
                                .key()?;
                            let key = (
                                product.type_id(),
                                match live_key {
                                    Some(crate::state::WalletKey::Integer(key)) => key.to_string(),
                                    Some(crate::state::WalletKey::Text(key)) => key,
                                    None => String::new(),
                                },
                            );
                            if let Some(price) = entry.price_per_item() {
                                price
                            } else if let Some(price) = prices.get(&key) {
                                price.clone()
                            } else {
                                let price = product.amount_product(customer).await?;
                                prices.insert(key, price.clone());
                                price
                            }
                        };
                        let sender = cast.get_wallet(customer.wallet_target(), true).await?;
                        let receiver = cast
                            .get_wallet(
                                entry
                                    .receiving()
                                    .copied()
                                    .unwrap_or(crate::models::WalletTarget::Holder(product)),
                                true,
                            )
                            .await?;
                        let meta = laravel::resolve::<dyn crate::assistant::OperationAssistant>()
                            .await
                            .map_err(Error::from_framework_transport)?
                            .meta(basket.as_ref(), product)?;
                        prepared.push(
                            wallet
                                .prepare_transfer(
                                    (customer.wallet_target(), sender.clone()),
                                    (crate::models::WalletTarget::Holder(product), receiver),
                                    crate::transfer::TransferStatus::Paid,
                                    price.into(),
                                    meta.map(crate::transfer::TransferExtra::Metadata),
                                )
                                .await?,
                        );
                    }
                }
                if prepared.is_empty() {
                    return Err(Error::runtime("At least one transfer must be prepared"));
                }
                if !force && !free {
                    wallet.check_transfers(&prepared).await?;
                }
                wallet.apply_transfers(prepared).await
            })
            .await
    }
}

/// Product values override named basket values; numeric entries append in order.
pub(crate) fn payment_meta(
    basket: crate::Metadata,
    product: Option<crate::Metadata>,
) -> Result<Option<crate::Metadata>, Error> {
    let Some(product) = product else {
        return Ok(
            if basket.as_array().is_some_and(Vec::is_empty)
                || basket.as_object().is_some_and(serde_json::Map::is_empty)
            {
                None
            } else {
                Some(basket)
            },
        );
    };
    let mut values = indexmap::IndexMap::new();
    let mut next = 0usize;
    for input in [basket, product] {
        let entries: Vec<_> = match input {
            serde_json::Value::Array(items) => items
                .into_iter()
                .enumerate()
                .map(|(key, value)| (key.to_string(), value))
                .collect(),
            serde_json::Value::Object(items) => items.into_iter().collect(),
            _ => {
                return Err(Error::runtime(
                    "Payment metadata must be an array or object",
                ));
            }
        };
        for (key, value) in entries {
            if key
                .parse::<i64>()
                .is_ok_and(|number| number.to_string() == key)
            {
                values.insert(next.to_string(), value);
                next += 1;
            } else {
                values.insert(key, value);
            }
        }
    }
    Ok(Some(
        if values
            .keys()
            .enumerate()
            .all(|(index, key)| *key == index.to_string())
        {
            serde_json::Value::Array(values.into_values().collect())
        } else {
            serde_json::Value::Object(values.into_iter().collect())
        },
    ))
}

impl PaymentService {
    async fn reverse(
        &self,
        customer: &dyn Customer,
        basket: &dyn crate::basket::BasketContract,
        force: bool,
        gifts: bool,
    ) -> Result<bool, Error> {
        let connection = laravel::resolve::<crate::database::ConnectionService>()
            .await
            .map_err(Error::from_framework_transport)?;
        if !connection.get().in_transaction() {
            return self.reverse_atomic(customer, basket, force, gifts).await;
        }
        // A parent transaction may catch an error or commit after a false
        // result. Give this refund its own rollback boundary in either case.
        let scope = Arc::new(());
        let result = connection
            .get()
            .transaction(async |_| {
                if self.reverse_atomic(customer, basket, force, gifts).await? {
                    Ok(())
                } else {
                    Err(crate::database::refund_rollback(scope.clone()))
                }
            })
            .await;
        match result {
            Ok(()) => Ok(true),
            Err(error) if crate::database::is_refund_rollback(&error, &scope) => Ok(false),
            Err(error) => Err(Error::from_framework_transport(error)),
        }
    }

    async fn reverse_atomic(
        &self,
        customer: &dyn Customer,
        basket: &dyn crate::basket::BasketContract,
        force: bool,
        gifts: bool,
    ) -> Result<bool, Error> {
        let atomic = laravel::resolve::<crate::atomic::AtomicService>()
            .await
            .map_err(Error::from_framework_transport)?;
        let cast = laravel::resolve::<dyn crate::cast::WalletCast>()
            .await
            .map_err(Error::from_framework_transport)?;
        let wallet = laravel::resolve::<crate::wallet::WalletService>()
            .await
            .map_err(Error::from_framework_transport)?;
        let eager = laravel::resolve::<dyn crate::eager::EagerLoader>()
            .await
            .map_err(Error::from_framework_transport)?;
        atomic
            .block(customer.wallet_target(), async || {
                eager.load_wallets(customer, basket).await?;
                let purchases = laravel::resolve::<crate::purchase::PurchaseService>()
                    .await
                    .map_err(Error::from_framework_transport)?
                    .already(customer, basket, gifts)
                    .await?;
                if i64::try_from(purchases.len())
                    .map_err(|_| Error::runtime("Purchase count exceeds supported range"))?
                    != basket.total()?
                {
                    return Err(Error::from_parts(
                        crate::ErrorKind::ModelNotFound,
                        format!(
                            "No query results for model [{}]",
                            laravel::resolve::<crate::records::ConfiguredRecordFactories>()
                                .await
                                .map_err(Error::from_framework_transport)?
                                .transfer_factory()
                                .route()
                                .model_identity
                                .as_ref()
                                .map(|identity| identity.morph_name())
                                .unwrap_or("unregistered transfer model")
                        ),
                        "2048",
                        crate::ErrorOrigin::Package,
                        None,
                    ));
                }
                let mut prepared = Vec::with_capacity(purchases.len());
                let mut ids = Vec::with_capacity(purchases.len());
                let mut selected = purchases.iter();
                for (_, item) in basket.items() {
                    for product in item.get_items()? {
                        let transfer = selected
                            .next()
                            .ok_or_else(|| Error::runtime("Missing selected purchase"))?;
                        ids.push(crate::persistence::integer_key(transfer.key().as_ref())?);
                        let withdrawal = transfer
                            .withdraw()
                            .await?
                            .ok_or_else(|| Error::missing_records(vec!["withdraw".into()]))?;
                        let destination = withdrawal.wallet().await?.ok_or_else(|| {
                            Error::missing_records(vec!["withdraw.wallet".into()])
                        })?;
                        let sender = cast
                            .get_wallet(
                                item.receiving()
                                    .copied()
                                    .unwrap_or(crate::models::WalletTarget::Holder(product)),
                                true,
                            )
                            .await?;
                        let deposit = transfer
                            .deposit()
                            .await?
                            .ok_or_else(|| Error::missing_records(vec!["deposit".into()]))?;
                        let meta = laravel::resolve::<dyn crate::assistant::OperationAssistant>()
                            .await
                            .map_err(Error::from_framework_transport)?
                            .meta(basket, product)?;
                        prepared.push(
                            wallet
                                .prepare_transfer(
                                    (crate::models::WalletTarget::Holder(product), sender),
                                    (
                                        crate::models::WalletTarget::Wallet(&destination),
                                        destination.clone(),
                                    ),
                                    crate::transfer::TransferStatus::Transfer,
                                    deposit.amount().into(),
                                    meta.map(crate::transfer::TransferExtra::Metadata),
                                )
                                .await?,
                        );
                    }
                }
                if prepared.is_empty() {
                    return Err(Error::runtime("There are no transfers to be refunded"));
                }
                crate::persistence::lock_refund(&purchases, &prepared).await?;
                if !force {
                    wallet.check_transfers(&prepared).await?;
                }
                wallet.apply_transfers(prepared).await?;
                laravel::resolve::<crate::transfer::TransferService>()
                    .await
                    .map_err(Error::from_framework_transport)?
                    .update_status_by_ids(crate::transfer::TransferStatus::Refund, &ids)
                    .await
            })
            .await
    }
}
