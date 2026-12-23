//! Numeric service contracts with behavior implemented in bounded source-driven TDD slices.
use crate::{Error, NumberInput};
mod legacy_float;
pub(crate) mod text_decimal;

pub(crate) fn legacy_float_text(value: f64) -> String {
    legacy_float::php_precision14_text(value)
}

pub struct MathService {
    scale: i64,
}

impl MathService {
    pub fn pow_ten(&self, value: impl Into<NumberInput>) -> Result<String, Error> {
        self.pow(NumberInput::Integer(10), value, None)
    }
    pub fn negative(&self, value: impl Into<NumberInput>) -> Result<String, Error> {
        text_decimal::negative(value.into())
    }
    pub fn new(scale: i64) -> Self {
        Self { scale }
    }
    pub fn abs(&self, value: impl Into<NumberInput>) -> Result<String, Error> {
        match value.into() {
            NumberInput::Integer(value) => {
                use num_traits::Signed;
                Ok(num_bigint::BigInt::from(value).abs().to_string())
            }
            NumberInput::LegacyFloat(value) => legacy_float::abs(value),
            NumberInput::Text(value) => text_decimal::abs(&value),
        }
    }
    pub fn ceil(&self, value: impl Into<NumberInput>) -> Result<String, Error> {
        text_decimal::ceil(value.into())
    }
    pub fn floor(&self, value: impl Into<NumberInput>) -> Result<String, Error> {
        text_decimal::floor(value.into())
    }
    pub fn compare(
        &self,
        first: impl Into<NumberInput>,
        second: impl Into<NumberInput>,
    ) -> Result<i64, Error> {
        text_decimal::compare(first.into(), second.into())
    }
    pub fn add(
        &self,
        first: impl Into<NumberInput>,
        second: impl Into<NumberInput>,
        scale: Option<i64>,
    ) -> Result<String, Error> {
        text_decimal::add(first.into(), second.into(), scale, self.scale)
    }
    pub fn sub(
        &self,
        first: impl Into<NumberInput>,
        second: impl Into<NumberInput>,
        scale: Option<i64>,
    ) -> Result<String, Error> {
        text_decimal::sub(first.into(), second.into(), scale, self.scale)
    }
    pub fn div(
        &self,
        first: impl Into<NumberInput>,
        second: impl Into<NumberInput>,
        scale: Option<i64>,
    ) -> Result<String, Error> {
        text_decimal::div(first.into(), second.into(), scale, self.scale)
    }
    pub fn mul(
        &self,
        first: impl Into<NumberInput>,
        second: impl Into<NumberInput>,
        scale: Option<i64>,
    ) -> Result<String, Error> {
        text_decimal::mul(first.into(), second.into(), scale, self.scale)
    }
    pub fn pow(
        &self,
        first: impl Into<NumberInput>,
        second: impl Into<NumberInput>,
        scale: Option<i64>,
    ) -> Result<String, Error> {
        text_decimal::pow(first.into(), second.into(), scale, self.scale)
    }
    pub fn round(&self, value: impl Into<NumberInput>, precision: i64) -> Result<String, Error> {
        text_decimal::round(value.into(), precision)
    }
}

/// Replaceable source numeric interface. Text currently carries UTF-8 only; PHP byte strings remain a tracked gap.
pub trait MathOperations: Send + Sync + 'static {
    fn add(
        &self,
        first: NumberInput,
        second: NumberInput,
        scale: Option<i64>,
    ) -> Result<String, Error>;
    fn sub(
        &self,
        first: NumberInput,
        second: NumberInput,
        scale: Option<i64>,
    ) -> Result<String, Error>;
    fn div(
        &self,
        first: NumberInput,
        second: NumberInput,
        scale: Option<i64>,
    ) -> Result<String, Error>;
    fn mul(
        &self,
        first: NumberInput,
        second: NumberInput,
        scale: Option<i64>,
    ) -> Result<String, Error>;
    fn pow(
        &self,
        first: NumberInput,
        second: NumberInput,
        scale: Option<i64>,
    ) -> Result<String, Error>;
    fn pow_ten(&self, number: NumberInput) -> Result<String, Error>;
    fn floor(&self, number: NumberInput) -> Result<String, Error>;
    fn ceil(&self, number: NumberInput) -> Result<String, Error>;
    fn abs(&self, number: NumberInput) -> Result<String, Error>;
    fn negative(&self, number: NumberInput) -> Result<String, Error>;
    fn round(&self, number: NumberInput, precision: i64) -> Result<String, Error>;
    fn compare(&self, first: NumberInput, second: NumberInput) -> Result<i64, Error>;
}

impl MathOperations for MathService {
    fn add(
        &self,
        first: NumberInput,
        second: NumberInput,
        scale: Option<i64>,
    ) -> Result<String, Error> {
        MathService::add(self, first, second, scale)
    }
    fn sub(
        &self,
        first: NumberInput,
        second: NumberInput,
        scale: Option<i64>,
    ) -> Result<String, Error> {
        MathService::sub(self, first, second, scale)
    }
    fn div(
        &self,
        first: NumberInput,
        second: NumberInput,
        scale: Option<i64>,
    ) -> Result<String, Error> {
        MathService::div(self, first, second, scale)
    }
    fn mul(
        &self,
        first: NumberInput,
        second: NumberInput,
        scale: Option<i64>,
    ) -> Result<String, Error> {
        MathService::mul(self, first, second, scale)
    }
    fn pow(
        &self,
        first: NumberInput,
        second: NumberInput,
        scale: Option<i64>,
    ) -> Result<String, Error> {
        MathService::pow(self, first, second, scale)
    }
    fn pow_ten(&self, number: NumberInput) -> Result<String, Error> {
        MathService::pow_ten(self, number)
    }
    fn floor(&self, number: NumberInput) -> Result<String, Error> {
        MathService::floor(self, number)
    }
    fn ceil(&self, number: NumberInput) -> Result<String, Error> {
        MathService::ceil(self, number)
    }
    fn abs(&self, number: NumberInput) -> Result<String, Error> {
        MathService::abs(self, number)
    }
    fn negative(&self, number: NumberInput) -> Result<String, Error> {
        MathService::negative(self, number)
    }
    fn round(&self, number: NumberInput, precision: i64) -> Result<String, Error> {
        MathService::round(self, number, precision)
    }
    fn compare(&self, first: NumberInput, second: NumberInput) -> Result<i64, Error> {
        MathService::compare(self, first, second)
    }
}

/// Generic argument convenience over one actual configured numeric service.
#[derive(Clone)]
pub struct Math {
    operations: std::sync::Arc<dyn MathOperations>,
}

impl From<std::sync::Arc<dyn MathOperations>> for Math {
    fn from(operations: std::sync::Arc<dyn MathOperations>) -> Self {
        Self { operations }
    }
}

impl From<laravel::container::Inject<dyn MathOperations>> for Math {
    fn from(operations: laravel::container::Inject<dyn MathOperations>) -> Self {
        Self::from(std::sync::Arc::<dyn MathOperations>::from(operations))
    }
}

impl Math {
    pub fn add(
        &self,
        first: impl Into<NumberInput>,
        second: impl Into<NumberInput>,
        scale: Option<i64>,
    ) -> Result<String, Error> {
        self.operations.add(first.into(), second.into(), scale)
    }
    pub fn sub(
        &self,
        first: impl Into<NumberInput>,
        second: impl Into<NumberInput>,
        scale: Option<i64>,
    ) -> Result<String, Error> {
        self.operations.sub(first.into(), second.into(), scale)
    }
    pub fn div(
        &self,
        first: impl Into<NumberInput>,
        second: impl Into<NumberInput>,
        scale: Option<i64>,
    ) -> Result<String, Error> {
        self.operations.div(first.into(), second.into(), scale)
    }
    pub fn mul(
        &self,
        first: impl Into<NumberInput>,
        second: impl Into<NumberInput>,
        scale: Option<i64>,
    ) -> Result<String, Error> {
        self.operations.mul(first.into(), second.into(), scale)
    }
    pub fn pow(
        &self,
        first: impl Into<NumberInput>,
        second: impl Into<NumberInput>,
        scale: Option<i64>,
    ) -> Result<String, Error> {
        self.operations.pow(first.into(), second.into(), scale)
    }
    pub fn pow_ten(&self, number: impl Into<NumberInput>) -> Result<String, Error> {
        self.operations.pow_ten(number.into())
    }
    pub fn floor(&self, number: impl Into<NumberInput>) -> Result<String, Error> {
        self.operations.floor(number.into())
    }
    pub fn ceil(&self, number: impl Into<NumberInput>) -> Result<String, Error> {
        self.operations.ceil(number.into())
    }
    pub fn abs(&self, number: impl Into<NumberInput>) -> Result<String, Error> {
        self.operations.abs(number.into())
    }
    pub fn negative(&self, number: impl Into<NumberInput>) -> Result<String, Error> {
        self.operations.negative(number.into())
    }
    pub fn round(&self, number: impl Into<NumberInput>, precision: i64) -> Result<String, Error> {
        self.operations.round(number.into(), precision)
    }
    pub fn compare(
        &self,
        first: impl Into<NumberInput>,
        second: impl Into<NumberInput>,
    ) -> Result<i64, Error> {
        self.operations.compare(first.into(), second.into())
    }
    pub fn round_default(&self, number: impl Into<NumberInput>) -> Result<String, Error> {
        self.round(number, 0)
    }
}
