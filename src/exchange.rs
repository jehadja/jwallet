//! Replaceable currency conversion with the bundled identity converter.
use crate::{Error, NumberInput};
#[async_trait::async_trait]
pub trait ExchangeConverter: Send + Sync {
    async fn convert_to(&self, from: &str, to: &str, amount: NumberInput) -> Result<String, Error>;
}
#[derive(Default)]
pub struct ExchangeService;
#[async_trait::async_trait]
impl ExchangeConverter for ExchangeService {
    async fn convert_to(
        &self,
        _from: &str,
        _to: &str,
        amount: NumberInput,
    ) -> Result<String, Error> {
        Ok(match amount {
            NumberInput::Integer(value) => value.to_string(),
            NumberInput::Text(value) => value,
            NumberInput::LegacyFloat(value) => crate::math::legacy_float_text(value),
        })
    }
}
