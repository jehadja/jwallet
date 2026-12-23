//! Minor/fractional unit conversions implemented in bounded source-driven TDD slices.
use crate::{Error, NumberInput};

#[derive(Default)]
pub struct FormatterService;
impl FormatterService {
    pub fn new() -> Self {
        Self
    }
    pub fn int_value(
        &self,
        value: impl Into<NumberInput>,
        decimal_places: i64,
    ) -> Result<String, Error> {
        crate::math::text_decimal::formatter_int(value.into(), decimal_places)
    }
    pub fn float_value(
        &self,
        value: impl Into<NumberInput>,
        decimal_places: i64,
    ) -> Result<String, Error> {
        crate::math::text_decimal::formatter_float(value.into(), decimal_places)
    }
}

/// Replaceable source numeric interface. Text currently carries UTF-8 only; PHP byte strings remain a tracked gap.
pub trait FormatterOperations: Send + Sync + 'static {
    fn int_value(&self, amount: NumberInput, decimal_places: i64) -> Result<String, Error>;
    fn float_value(&self, amount: NumberInput, decimal_places: i64) -> Result<String, Error>;
}

impl FormatterOperations for FormatterService {
    fn int_value(&self, amount: NumberInput, decimal_places: i64) -> Result<String, Error> {
        FormatterService::int_value(self, amount, decimal_places)
    }
    fn float_value(&self, amount: NumberInput, decimal_places: i64) -> Result<String, Error> {
        FormatterService::float_value(self, amount, decimal_places)
    }
}

/// Generic argument convenience over one actual configured numeric service.
#[derive(Clone)]
pub struct Formatter {
    operations: std::sync::Arc<dyn FormatterOperations>,
}

impl From<std::sync::Arc<dyn FormatterOperations>> for Formatter {
    fn from(operations: std::sync::Arc<dyn FormatterOperations>) -> Self {
        Self { operations }
    }
}

impl From<laravel::container::Inject<dyn FormatterOperations>> for Formatter {
    fn from(operations: laravel::container::Inject<dyn FormatterOperations>) -> Self {
        Self::from(std::sync::Arc::<dyn FormatterOperations>::from(operations))
    }
}

impl Formatter {
    pub fn int_value(
        &self,
        amount: impl Into<NumberInput>,
        decimal_places: i64,
    ) -> Result<String, Error> {
        self.operations.int_value(amount.into(), decimal_places)
    }
    pub fn float_value(
        &self,
        amount: impl Into<NumberInput>,
        decimal_places: i64,
    ) -> Result<String, Error> {
        self.operations.float_value(amount.into(), decimal_places)
    }
}
