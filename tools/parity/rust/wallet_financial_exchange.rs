//! Source fixture conversion policies; arithmetic delegates to the real package math.
use jwallet::{
    Error, NumberInput,
    exchange::ExchangeConverter,
    math::{Math, MathOperations},
};
use std::sync::Arc;

pub struct MyExchange {
    math: Math,
    reverse: String,
}
impl MyExchange {
    pub fn new(math: Arc<dyn MathOperations>) -> Result<Self, Error> {
        let math = Math::from(math);
        let reverse = math.div(1, 67.61, None)?;
        Ok(Self { math, reverse })
    }
}
#[async_trait::async_trait]
impl ExchangeConverter for MyExchange {
    async fn convert_to(&self, from: &str, to: &str, amount: NumberInput) -> Result<String, Error> {
        let rate = match (from, to) {
            ("USD", "RUB") => NumberInput::LegacyFloat(67.61),
            ("RUB", "USD") => NumberInput::Text(self.reverse.clone()),
            _ => NumberInput::LegacyFloat(1.0),
        };
        self.math.mul(amount, rate, None)
    }
}
pub struct UsdBtcConverter {
    math: Math,
}
impl UsdBtcConverter {
    pub fn new(math: Arc<dyn MathOperations>) -> Self {
        Self {
            math: Math::from(math),
        }
    }
}
#[async_trait::async_trait]
impl ExchangeConverter for UsdBtcConverter {
    async fn convert_to(&self, from: &str, to: &str, amount: NumberInput) -> Result<String, Error> {
        let rate = if (from, to) == ("USD", "BTC") {
            0.004636
        } else {
            1.0
        };
        self.math.mul(amount, rate, None)
    }
}
pub fn create_usd_btc_app() -> laravel::Application {
    crate::observer::observe_builder(crate::support::app_builder())
        .with_services(|services| {
            services.bind_as(async |container| {
                Ok(Arc::new(UsdBtcConverter::new(
                    container.resolve::<dyn MathOperations>().await?,
                )) as Arc<dyn ExchangeConverter>)
            });
        })
        .create()
}
