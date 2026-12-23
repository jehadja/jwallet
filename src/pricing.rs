//! Original-object discount capabilities and exact recipient fee calculations.
use crate::{
    Error, ErrorKind, ErrorOrigin, NumberInput,
    models::WalletTarget,
    product::{Customer, ScalarNumber},
};

#[derive(Default)]
pub struct DiscountService;
impl DiscountService {
    pub async fn get_discount(
        &self,
        customer: WalletTarget<'_>,
        product: WalletTarget<'_>,
    ) -> Result<i64, Error> {
        let customer: Option<&dyn Customer> = match customer {
            WalletTarget::Holder(owner) => owner.customer(),
            WalletTarget::Wallet(wallet) => Some(wallet),
        };
        let Some(customer) = customer else {
            return Ok(0);
        };
        let discount = match product {
            WalletTarget::Holder(owner) => owner.discount(),
            WalletTarget::Wallet(wallet) => wallet.discount_capability(),
        };
        let Some(discount) = discount else {
            return Ok(0);
        };
        match discount.personal_discount(customer).await? {
            ScalarNumber::Integer(value) => Ok(value),
            ScalarNumber::LegacyFloat(value) => {
                let value = value.trunc();
                if !value.is_finite() || value < i64::MIN as f64 || value >= -(i64::MIN as f64) {
                    return Err(Error::from_parts(
                        ErrorKind::IntegerOverflow,
                        "Discount does not fit in an i64",
                        "0",
                        ErrorOrigin::External,
                        None,
                    ));
                }
                Ok(value as i64)
            }
        }
    }
}

#[derive(Default)]
pub struct TaxService;
impl TaxService {
    pub async fn get_fee(
        &self,
        wallet: WalletTarget<'_>,
        amount: impl Into<NumberInput>,
    ) -> Result<String, Error> {
        let (taxable, minimum, maximum) = match wallet {
            WalletTarget::Holder(owner) => (
                owner.taxable(),
                owner.minimal_taxable(),
                owner.maximal_taxable(),
            ),
            WalletTarget::Wallet(wallet) => (
                wallet.taxable_capability(),
                wallet.minimal_taxable_capability(),
                wallet.maximal_taxable_capability(),
            ),
        };
        if taxable.is_none() && minimum.is_none() && maximum.is_none() {
            return Ok("0".to_owned());
        }
        let math = laravel::resolve::<dyn crate::math::MathOperations>()
            .await
            .map_err(Error::from_framework_transport)?;
        let mut fee = NumberInput::Integer(0);
        if let Some(taxable) = taxable {
            let percent = number(taxable.fee_percent().await?);
            let multiplied = math.mul(amount.into(), percent, Some(0))?;
            let recipient = laravel::resolve::<dyn crate::cast::WalletCast>()
                .await
                .map_err(Error::from_framework_transport)?
                .get_wallet(wallet, true)
                .await?;
            let divided = math.div(
                multiplied.into(),
                100.into(),
                Some(recipient.decimal_places()),
            )?;
            fee = math.floor(divided.into())?.into();
        }
        if let Some(minimum) = minimum {
            let minimum = number(minimum.minimal_fee().await?);
            if math.compare(fee.clone(), minimum.clone())? < 0 {
                fee = minimum;
            }
        }
        if let Some(maximum) = maximum {
            let maximum = number(maximum.maximal_fee().await?);
            if math.compare(maximum.clone(), fee.clone())? < 0 {
                fee = maximum;
            }
        }
        Ok(match fee {
            NumberInput::Integer(value) => value.to_string(),
            NumberInput::Text(value) => value,
            NumberInput::LegacyFloat(value) => crate::math::legacy_float_text(value),
        })
    }
}
fn number(value: ScalarNumber) -> NumberInput {
    match value {
        ScalarNumber::Integer(value) => NumberInput::Integer(value),
        ScalarNumber::LegacyFloat(value) => NumberInput::LegacyFloat(value),
    }
}

/// Replaceable discount calculation over the original sender and recipient.
#[async_trait::async_trait]
pub trait DiscountPolicy: Send + Sync {
    async fn get_discount(
        &self,
        customer: WalletTarget<'_>,
        product: WalletTarget<'_>,
    ) -> Result<i64, Error>;
}
#[async_trait::async_trait]
impl DiscountPolicy for DiscountService {
    async fn get_discount(
        &self,
        customer: WalletTarget<'_>,
        product: WalletTarget<'_>,
    ) -> Result<i64, Error> {
        DiscountService::get_discount(self, customer, product).await
    }
}
/// Replaceable exact fee calculation; the input keeps its numeric identity.
#[async_trait::async_trait]
pub trait TaxPolicy: Send + Sync {
    async fn get_fee(&self, wallet: WalletTarget<'_>, amount: NumberInput)
    -> Result<String, Error>;
}
#[async_trait::async_trait]
impl TaxPolicy for TaxService {
    async fn get_fee(
        &self,
        wallet: WalletTarget<'_>,
        amount: NumberInput,
    ) -> Result<String, Error> {
        TaxService::get_fee(self, wallet, amount).await
    }
}
