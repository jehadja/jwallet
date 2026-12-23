//! Exact decimal input and bounded Math.abs/ceil/floor/round/compare/add/sub/mul/div/pow behavior; raw bytes remain an API gap.
//! Grammar and error formatting follow MIT-licensed bavix/laravel-wallet and Brick Math.
//! Retained notices: LICENSE and licenses/brick-math-MIT.txt.
use num_bigint::BigInt;
use num_integer::Integer;
use num_traits::{One, Signed, ToPrimitive, Zero};

use crate::{Error, ErrorKind, ErrorOrigin, NumberInput};

struct Decimal {
    coefficient: BigInt,
    scale: i64,
}

/// Exact stored-value aggregation, independent of configured service scale or overrides.
pub(crate) fn exact_sum(values: impl IntoIterator<Item = String>) -> Result<String, Error> {
    let mut sum = ExactSum::new();
    for value in values {
        sum.push(value)?;
    }
    sum.finish()
}

/// Accumulate exact ledger text from a query cursor. Normalize only once at
/// the end, regardless of how the driver batches the rows.
pub(crate) struct ExactSum(Decimal);

impl ExactSum {
    pub(crate) fn new() -> Self {
        Self(Decimal {
            coefficient: BigInt::zero(),
            scale: 0,
        })
    }

    pub(crate) fn push(&mut self, value: String) -> Result<(), Error> {
        let sum = &mut self.0;
        let mut value = from_number(NumberInput::Text(value))?;
        if sum.coefficient.is_zero() {
            *sum = value;
            return Ok(());
        }
        if value.coefficient.is_zero() {
            return Ok(());
        }
        if sum.scale > value.scale {
            let difference = sum
                .scale
                .checked_sub(value.scale)
                .ok_or_else(representation_invariant)?;
            value.coefficient *= power(10, difference.unsigned_abs());
        } else if value.scale > sum.scale {
            let difference = value
                .scale
                .checked_sub(sum.scale)
                .ok_or_else(representation_invariant)?;
            sum.coefficient *= power(10, difference.unsigned_abs());
            sum.scale = value.scale;
        }
        sum.coefficient += value.coefficient;
        Ok(())
    }

    pub(crate) fn finish(self) -> Result<String, Error> {
        let mut sum = self.0;
        if sum.coefficient.is_zero() {
            return Ok("0".to_owned());
        }
        while sum.scale > 0 && sum.coefficient.is_multiple_of(&BigInt::from(10_u8)) {
            sum.coefficient /= 10_u8;
            sum.scale -= 1;
        }
        sum.signed_string()
    }
}

pub(crate) fn formatter_int(value: NumberInput, decimal_places: i64) -> Result<String, Error> {
    // Source creates ten^places BEFORE parsing the amount, even for zero/error inputs.
    let multiplier = Decimal {
        coefficient: power(10, decimal_places.max(0).unsigned_abs()),
        scale: 0,
    };
    let number = from_number(value)?;
    let product = if number.scale == 0 && number.coefficient.is_one() {
        multiplier
    } else if multiplier.coefficient.is_one() {
        number
    } else {
        Decimal {
            coefficient: if number.coefficient.is_zero() {
                BigInt::zero()
            } else {
                multiplier.coefficient * number.coefficient
            },
            scale: number.scale,
        }
    };
    product.into_scaled_down_string(0)
}

pub(crate) fn formatter_float(value: NumberInput, decimal_places: i64) -> Result<String, Error> {
    // ofUnscaledValue converts to an exact BigInteger BEFORE selected-scale rendering.
    let coefficient = match value {
        NumberInput::Integer(value) => BigInt::from(value),
        NumberInput::Text(value) => formatter_integer_text(&value)?,
        NumberInput::LegacyFloat(value) => {
            formatter_integer_text(&super::legacy_float::php_precision14_text(value))?
        }
    };
    let scale = decimal_places.max(0);
    Decimal { coefficient, scale }.into_scaled_down_string(scale)
}

fn formatter_integer_text(value: &str) -> Result<BigInt, Error> {
    if let Some((numerator, denominator)) = value.split_once('/') {
        let negative = numerator.starts_with('-');
        let numerator = numerator.strip_prefix(['-', '+']).unwrap_or(numerator);
        if numerator.is_empty()
            || denominator.is_empty()
            || !numerator.bytes().all(|byte| byte.is_ascii_digit())
            || !denominator.bytes().all(|byte| byte.is_ascii_digit())
        {
            return Err(invalid_format(value));
        }
        if denominator.bytes().all(|byte| byte == b'0') {
            return Err(number_format(
                "The denominator of a rational number must not be zero.",
            ));
        }
        let mut numerator = parse_validated_digits(numerator)?;
        if negative {
            numerator = -numerator;
        }
        let denominator = parse_validated_digits(denominator)?;
        let (quotient, remainder) = numerator.div_rem(&denominator);
        if !remainder.is_zero() {
            // BigInteger conversion does not first convert rational input to a decimal.
            return Err(numeric_error(
                ErrorKind::RoundingNecessary,
                "This rational number cannot be represented as an integer without rounding.",
            ));
        }
        return Ok(quotient);
    }
    let number = parse_text(value)?;
    if number.coefficient.is_zero() || number.scale == 0 {
        return Ok(number.coefficient);
    }
    let (quotient, remainder) = number
        .coefficient
        .div_rem(&power(10, number.scale.unsigned_abs()));
    if !remainder.is_zero() {
        return Err(numeric_error(
            ErrorKind::RoundingNecessary,
            "This decimal number cannot be represented as an integer without rounding.",
        ));
    }
    Ok(quotient)
}

pub(super) fn abs(value: &str) -> Result<String, Error> {
    parse_text(value)?.absolute_string()
}

pub(super) fn negative(value: NumberInput) -> Result<String, Error> {
    let mut number = from_number(value)?;
    number.coefficient = -number.coefficient;
    number.signed_string()
}

pub(super) fn ceil(value: NumberInput) -> Result<String, Error> {
    let number = from_number(value)?;
    // Source division by positive one at matching scale zero returns directly.
    if number.scale == 0 {
        return Ok(number.coefficient.to_string());
    }
    // Source prepares this denominator even when the numerator is zero.
    let denominator = power(10, number.scale.unsigned_abs());
    let (mut quotient, remainder) = number.coefficient.div_rem(&denominator);
    if remainder.is_positive() {
        quotient += 1_u8;
    }
    Ok(quotient.to_string())
}

pub(super) fn floor(value: NumberInput) -> Result<String, Error> {
    let number = from_number(value)?;
    if number.scale == 0 {
        return Ok(number.coefficient.to_string());
    }
    // Source still prepares q=10^scale for a zero numerator.
    let denominator = power(10, number.scale.unsigned_abs());
    let (mut quotient, remainder) = number.coefficient.div_rem(&denominator);
    if remainder.is_negative() {
        quotient -= 1_u8;
    }
    Ok(quotient.to_string())
}

pub(super) fn round(value: NumberInput, precision: i64) -> Result<String, Error> {
    let mut number = from_number(value)?;
    // Receiver parsing precedes source dividedBy's scale validation.
    if precision < 0 {
        return Err(numeric_error(
            ErrorKind::NumericInvalidArgument,
            "The scale must not be negative.",
        ));
    }
    if number.scale == precision {
        return number.into_scaled_down_string(precision);
    }
    // Source first prepares p at one.scale + precision, retaining zero's shortcut.
    if !number.coefficient.is_zero() && precision > number.scale {
        number.coefficient *= power(10, (precision - number.scale).unsigned_abs());
    }
    // Then q is prepared even for zero p; a negative requested scale is valid.
    let q_request = number.scale - precision;
    let denominator = if q_request > 0 {
        power(10, q_request.unsigned_abs())
    } else {
        BigInt::one()
    };
    let (mut quotient, remainder) = number.coefficient.div_rem(&denominator);
    if remainder.abs() * 2_u8 >= denominator {
        if remainder.is_negative() {
            quotient -= 1_u8;
        } else {
            quotient += 1_u8;
        }
    }
    Decimal {
        coefficient: quotient,
        scale: precision,
    }
    .into_scaled_down_string(precision)
}

pub(super) fn add(
    first: NumberInput,
    second: NumberInput,
    requested_scale: Option<i64>,
    constructor_scale: i64,
) -> Result<String, Error> {
    let mut first = from_number(first)?;
    let mut second = from_number(second)?;
    // Source plus preserves these operand/scale-sensitive zero shortcuts.
    let sum = if second.coefficient.is_zero() && second.scale <= first.scale {
        first
    } else if first.coefficient.is_zero() && first.scale <= second.scale {
        second
    } else {
        if !second.coefficient.is_zero() && first.scale > second.scale {
            let difference = first
                .scale
                .checked_sub(second.scale)
                .ok_or_else(representation_invariant)?;
            second.coefficient *= power(10, difference.unsigned_abs());
        } else if !first.coefficient.is_zero() && first.scale < second.scale {
            let difference = second
                .scale
                .checked_sub(first.scale)
                .ok_or_else(representation_invariant)?;
            first.coefficient *= power(10, difference.unsigned_abs());
        }
        first.coefficient += second.coefficient;
        first.scale = first.scale.max(second.scale);
        first
    };
    sum.into_scaled_down_string(requested_scale.unwrap_or(constructor_scale).max(0))
}

pub(super) fn sub(
    first: NumberInput,
    second: NumberInput,
    requested_scale: Option<i64>,
    constructor_scale: i64,
) -> Result<String, Error> {
    let mut first = from_number(first)?;
    let mut second = from_number(second)?;
    let difference = if second.coefficient.is_zero() && second.scale <= first.scale {
        first
    } else if first.coefficient.is_zero() && first.scale <= second.scale {
        // Source minus returns the negated second decimal, retaining its scale.
        second.coefficient = -second.coefficient;
        second
    } else {
        if !second.coefficient.is_zero() && first.scale > second.scale {
            let difference = first
                .scale
                .checked_sub(second.scale)
                .ok_or_else(representation_invariant)?;
            second.coefficient *= power(10, difference.unsigned_abs());
        } else if !first.coefficient.is_zero() && first.scale < second.scale {
            let difference = second
                .scale
                .checked_sub(first.scale)
                .ok_or_else(representation_invariant)?;
            first.coefficient *= power(10, difference.unsigned_abs());
        }
        first.coefficient -= second.coefficient;
        first.scale = first.scale.max(second.scale);
        first
    };
    difference.into_scaled_down_string(requested_scale.unwrap_or(constructor_scale).max(0))
}

pub(super) fn mul(
    first: NumberInput,
    second: NumberInput,
    requested_scale: Option<i64>,
    constructor_scale: i64,
) -> Result<String, Error> {
    let first = from_number(first)?;
    let second = from_number(second)?;
    let product = if second.scale == 0 && second.coefficient.is_one() {
        first
    } else if first.scale == 0 && first.coefficient.is_one() {
        second
    } else {
        // Source checks native scale overflow BEFORE its zero-product shortcut.
        let scale = first.scale.checked_add(second.scale).ok_or_else(|| {
            numeric_error(
                ErrorKind::IntegerOverflow,
                format!(
                    "Cannot compute {} + {} because the result is outside the native integer range [{}, {}].",
                    first.scale, second.scale, i64::MIN, i64::MAX
                ),
            )
        })?;
        let coefficient = if first.coefficient.is_zero() || second.coefficient.is_zero() {
            BigInt::zero()
        } else {
            first.coefficient * second.coefficient
        };
        Decimal { coefficient, scale }
    };
    product.into_scaled_down_string(requested_scale.unwrap_or(constructor_scale).max(0))
}

pub(super) fn div(
    first: NumberInput,
    second: NumberInput,
    requested_scale: Option<i64>,
    constructor_scale: i64,
) -> Result<String, Error> {
    let mut first = from_number(first)?;
    let mut second = from_number(second)?;
    let target_scale = requested_scale.unwrap_or(constructor_scale).max(0);
    if second.coefficient.is_zero() {
        return Err(numeric_error(
            ErrorKind::DivisionByZero,
            "Division by zero.",
        ));
    }
    if second.scale == 0 && second.coefficient.is_one() && target_scale == first.scale {
        return first.into_scaled_down_string(target_scale);
    }
    // Preserve source Safe::add before p scaling, even when the numerator is zero.
    let p_request = second.scale.checked_add(target_scale).ok_or_else(|| {
        numeric_error(
            ErrorKind::IntegerOverflow,
            format!(
                "Cannot compute {} + {} because the result is outside the native integer range [{}, {}].",
                second.scale, target_scale, i64::MIN, i64::MAX
            ),
        )
    })?;
    if !first.coefficient.is_zero() && p_request > first.scale {
        let difference = p_request
            .checked_sub(first.scale)
            .ok_or_else(representation_invariant)?;
        first.coefficient *= power(10, difference.unsigned_abs());
    }
    // A negative request is valid. A zero p does not skip source denominator scaling.
    let q_request = first.scale.checked_sub(target_scale).ok_or_else(|| {
        numeric_error(
            ErrorKind::IntegerOverflow,
            format!(
                "Cannot compute {} - {} because the result is outside the native integer range [{}, {}].",
                first.scale, target_scale, i64::MIN, i64::MAX
            ),
        )
    })?;
    if q_request > second.scale {
        let difference = q_request
            .checked_sub(second.scale)
            .ok_or_else(representation_invariant)?;
        second.coefficient *= power(10, difference.unsigned_abs());
    }
    Decimal {
        coefficient: first.coefficient / second.coefficient,
        scale: target_scale,
    }
    .into_scaled_down_string(target_scale)
}

pub(super) fn pow(
    first: NumberInput,
    second: NumberInput,
    requested_scale: Option<i64>,
    constructor_scale: i64,
) -> Result<String, Error> {
    // Source parses the base even when the native exponent will become zero.
    let first = from_number(first)?;
    let exponent = native_positive_exponent(second)?;
    let powered = match exponent {
        0 => Decimal {
            coefficient: BigInt::one(),
            scale: 0,
        },
        1 => first,
        _ => {
            // These source shortcuts precede Safe::mul; zero coefficients do not.
            let scale = first.scale.checked_mul(exponent).ok_or_else(|| {
                numeric_error(
                    ErrorKind::IntegerOverflow,
                    format!(
                        "Cannot compute {} * {} because the result is outside the native integer range [{}, {}].",
                        first.scale, exponent, i64::MIN, i64::MAX
                    ),
                )
            })?;
            Decimal {
                coefficient: coefficient_power(first.coefficient, exponent.unsigned_abs()),
                scale,
            }
        }
    };
    powered.into_scaled_down_string(requested_scale.unwrap_or(constructor_scale).max(0))
}

// This is PHP's native exponent conversion, separate from monetary Text parsing
// and from the precision14 Float-to-decimal input boundary.
fn native_positive_exponent(value: NumberInput) -> Result<i64, Error> {
    let integer = match value {
        NumberInput::Integer(value) => value,
        NumberInput::LegacyFloat(value) => native_float_integer(value),
        NumberInput::Text(value) => native_string_integer(&value)?,
    };
    Ok(integer.max(0))
}

fn native_float_integer(value: f64) -> i64 {
    let bits = value.to_bits();
    let exponent_bits = (bits >> 52) & 0x7ff;
    if exponent_bits == 0 || exponent_bits == 0x7ff {
        // Subnormals/zero truncate to zero; PHP casts nonfinite native Floats to zero.
        return 0;
    }
    let significand = (1_u64 << 52) | (bits & ((1_u64 << 52) - 1));
    let binary_exponent = exponent_bits as i32 - 1075;
    // Retain precisely the low64 bits of the truncated binary integer. This
    // explicit modulo conversion differs from Rust's saturating Float cast.
    let magnitude = match binary_exponent {
        64.. => 0,
        0..=63 => significand.wrapping_shl(binary_exponent.unsigned_abs()),
        ..=-64 => 0,
        _ => significand >> binary_exponent.unsigned_abs(),
    };
    let native_bits = if bits >> 63 != 0 {
        magnitude.wrapping_neg()
    } else {
        magnitude
    };
    // Reinterpret the native signed result BEFORE clamping negative exponents.
    i64::from_ne_bytes(native_bits.to_ne_bytes())
}

fn native_string_integer(value: &str) -> Result<i64, Error> {
    let bytes = value.as_bytes();
    let mut start = 0;
    while bytes
        .get(start)
        .is_some_and(|byte| matches!(byte, b' ' | b'\t' | b'\n' | b'\r' | 11 | 12))
    {
        start += 1;
    }
    let mut end = start;
    let negative = bytes.get(end) == Some(&b'-');
    if matches!(bytes.get(end), Some(b'+' | b'-')) {
        end += 1;
    }
    let integer_start = end;
    while bytes.get(end).is_some_and(u8::is_ascii_digit) {
        end += 1;
    }
    let integer_end = end;
    let mut digit_count = integer_end - integer_start;
    let mut float_syntax = bytes.get(end) == Some(&b'.');
    if float_syntax {
        end += 1;
        let fraction_start = end;
        while bytes.get(end).is_some_and(u8::is_ascii_digit) {
            end += 1;
        }
        digit_count += end - fraction_start;
    }
    if digit_count == 0 {
        return Ok(0);
    }
    if matches!(bytes.get(end), Some(b'e' | b'E')) {
        let mut exponent_end = end + 1;
        if matches!(bytes.get(exponent_end), Some(b'+' | b'-')) {
            exponent_end += 1;
        }
        let exponent_start = exponent_end;
        while bytes.get(exponent_end).is_some_and(u8::is_ascii_digit) {
            exponent_end += 1;
        }
        // An incomplete exponent is junk after the preceding numeric prefix.
        if exponent_end > exponent_start {
            end = exponent_end;
            float_syntax = true;
        }
    }
    if float_syntax {
        // PHP numeric string decimal/scientific syntax first rounds to binary64,
        // then uses a CAPPED integer conversion, unlike a native Float input.
        let parsed = value[start..end]
            .parse::<f64>()
            .map_err(|_| representation_invariant())?;
        return Ok(if parsed >= i64::MAX as f64 {
            i64::MAX
        } else if parsed <= i64::MIN as f64 {
            i64::MIN
        } else {
            native_float_integer(parsed)
        });
    }
    let mut integer = parse_validated_digits(&value[integer_start..integer_end])?;
    if negative {
        integer = -integer;
    }
    integer
        .clamp(BigInt::from(i64::MIN), BigInt::from(i64::MAX))
        .to_i64()
        .ok_or_else(representation_invariant)
}

fn coefficient_power(mut base: BigInt, mut exponent: u64) -> BigInt {
    let mut result = BigInt::one();
    while exponent != 0 {
        if exponent & 1 != 0 {
            result *= &base;
        }
        exponent >>= 1;
        if exponent != 0 {
            base = &base * &base;
        }
    }
    result
}

pub(super) fn compare(first: NumberInput, second: NumberInput) -> Result<i64, Error> {
    // Source parses the receiver before the second operand, even when zero is apparent.
    let mut first = from_number(first)?;
    let mut second = from_number(second)?;
    if !second.coefficient.is_zero() && first.scale > second.scale {
        let difference = first
            .scale
            .checked_sub(second.scale)
            .ok_or_else(representation_invariant)?;
        second.coefficient *= power(10, difference.unsigned_abs());
    } else if !first.coefficient.is_zero() && first.scale < second.scale {
        let difference = second
            .scale
            .checked_sub(first.scale)
            .ok_or_else(representation_invariant)?;
        first.coefficient *= power(10, difference.unsigned_abs());
    }
    Ok(match first.coefficient.cmp(&second.coefficient) {
        std::cmp::Ordering::Less => -1,
        std::cmp::Ordering::Equal => 0,
        std::cmp::Ordering::Greater => 1,
    })
}

/// Test the exact parsed coefficient, independent of the configured arithmetic scale.
pub(crate) fn is_integral(value: &str) -> Result<bool, Error> {
    let digits = value.strip_prefix(['-', '+']).unwrap_or(value);
    if !digits.is_empty() && digits.bytes().all(|byte| byte.is_ascii_digit()) {
        return Ok(true);
    }
    let Decimal { coefficient, scale } = parse_text(value)?;
    if scale == 0 || coefficient.is_zero() {
        return Ok(true);
    }
    // Avoid allocating 10^scale for tiny scientific-notation inputs.
    let digits = coefficient.to_str_radix(10);
    Ok(digits.len() - digits.trim_end_matches('0').len()
        >= usize::try_from(scale).map_err(|_| representation_invariant())?)
}

fn from_number(value: NumberInput) -> Result<Decimal, Error> {
    match value {
        NumberInput::Integer(value) => Ok(Decimal {
            coefficient: BigInt::from(value),
            scale: 0,
        }),
        NumberInput::Text(value) => parse_text(&value),
        NumberInput::LegacyFloat(value) => {
            parse_text(&super::legacy_float::php_precision14_text(value))
        }
    }
}

fn parse_text(value: &str) -> Result<Decimal, Error> {
    if value.is_empty() {
        return Err(number_format("The number must not be empty."));
    }
    if value.contains('/') {
        parse_rational(value)
    } else {
        parse_numerical(value)
    }
}

fn parse_numerical(value: &str) -> Result<Decimal, Error> {
    let bytes = value.as_bytes();
    let negative = bytes[0] == b'-';
    let mut cursor = usize::from(matches!(bytes[0], b'-' | b'+'));
    let integral_start = cursor;
    scan_digits(bytes, &mut cursor);
    let integral_end = cursor;
    let has_point = bytes.get(cursor) == Some(&b'.');
    if has_point {
        cursor += 1;
    }
    let fractional_start = cursor;
    if has_point {
        scan_digits(bytes, &mut cursor);
    }
    let fractional_end = cursor;
    if integral_start == integral_end && fractional_start == fractional_end {
        return Err(invalid_format(value));
    }
    let exponent_text = if matches!(bytes.get(cursor), Some(b'e' | b'E')) {
        cursor += 1;
        let start = cursor;
        if matches!(bytes.get(cursor), Some(b'-' | b'+')) {
            cursor += 1;
        }
        let digits_start = cursor;
        scan_digits(bytes, &mut cursor);
        if digits_start == cursor {
            return Err(invalid_format(value));
        }
        Some(&value[start..cursor])
    } else {
        None
    };
    // Source validates the complete grammar before exponent range or zero shortcuts.
    if cursor != bytes.len() {
        return Err(invalid_format(value));
    }
    let exponent = exponent_text
        .map(str::parse::<i64>)
        .transpose()
        .map_err(|_| exponent_too_large())?
        .unwrap_or(0);
    let fractional_digits =
        i64::try_from(fractional_end - fractional_start).map_err(|_| too_many_digits())?;
    let scale = fractional_digits
        .checked_sub(exponent)
        .ok_or_else(exponent_too_large)?;
    let coefficient_text = format!(
        "{}{}",
        &value[integral_start..integral_end],
        &value[fractional_start..fractional_end]
    );
    let cleaned = coefficient_text.trim_start_matches('0');
    let cleaned = if cleaned.is_empty() { "0" } else { cleaned };
    if has_point || exponent_text.is_some() {
        let digits = i64::try_from(cleaned.len()).map_err(|_| too_many_digits())?;
        // BigNumber computes these expressions before padding or a zero shortcut.
        if scale < 0 && cleaned != "0" {
            digits.checked_sub(scale).ok_or_else(too_many_digits)?;
        } else {
            let fractional_length = scale.checked_add(1).ok_or_else(too_many_digits)?;
            let _expanded_digits = digits.max(fractional_length);
        }
    }
    let mut coefficient = parse_validated_digits(cleaned)?;
    let scale = if scale < 0 {
        if !coefficient.is_zero() {
            coefficient *= power(10, scale.unsigned_abs());
        }
        0
    } else {
        scale
    };
    if negative {
        coefficient = -coefficient;
    }
    Ok(Decimal { coefficient, scale })
}

fn scan_digits(bytes: &[u8], cursor: &mut usize) {
    while bytes.get(*cursor).is_some_and(u8::is_ascii_digit) {
        *cursor += 1;
    }
}

fn parse_rational(value: &str) -> Result<Decimal, Error> {
    let (numerator, denominator) = value.split_once('/').ok_or_else(|| invalid_format(value))?;
    let negative = numerator.starts_with('-');
    let numerator = numerator.strip_prefix(['-', '+']).unwrap_or(numerator);
    if numerator.is_empty()
        || denominator.is_empty()
        || !numerator.bytes().all(|byte| byte.is_ascii_digit())
        || !denominator.bytes().all(|byte| byte.is_ascii_digit())
    {
        return Err(invalid_format(value));
    }
    if denominator.bytes().all(|byte| byte == b'0') {
        return Err(number_format(
            "The denominator of a rational number must not be zero.",
        ));
    }
    let mut numerator = parse_validated_digits(numerator)?;
    let mut denominator = parse_validated_digits(denominator)?;
    if negative {
        numerator = -numerator;
    }
    let divisor = numerator.gcd(&denominator);
    numerator /= &divisor;
    denominator /= divisor;
    let twos = factor_out(&mut denominator, 2)?;
    let fives = factor_out(&mut denominator, 5)?;
    if denominator != BigInt::from(1_u8) {
        return Err(numeric_error(
            ErrorKind::RoundingNecessary,
            "This rational number has a non-terminating decimal expansion and cannot be represented as a decimal without rounding.",
        ));
    }
    let scale = twos.max(fives);
    let mut coefficient = numerator * power(2, scale - twos) * power(5, scale - fives);
    let mut scale = i64::try_from(scale).map_err(|_| representation_invariant())?;
    // Rational conversion alone strips trailing zeros; numerical Text retains them.
    while scale > 0 && coefficient.is_multiple_of(&BigInt::from(10_u8)) {
        coefficient /= 10_u8;
        scale -= 1;
    }
    Ok(Decimal { coefficient, scale })
}

fn factor_out(value: &mut BigInt, prime: u8) -> Result<u64, Error> {
    let prime = BigInt::from(prime);
    let mut count = 0_u64;
    while value.is_multiple_of(&prime) {
        *value /= &prime;
        count = count.checked_add(1).ok_or_else(representation_invariant)?;
    }
    Ok(count)
}

// Source-width exponents never narrow to BigInt's inherent u32 pow argument.
fn power(base: u8, mut exponent: u64) -> BigInt {
    let mut base = BigInt::from(base);
    let mut result = BigInt::from(1_u8);
    while exponent != 0 {
        if exponent & 1 != 0 {
            result *= &base;
        }
        exponent >>= 1;
        if exponent != 0 {
            base = &base * &base;
        }
    }
    result
}

fn parse_validated_digits(value: &str) -> Result<BigInt, Error> {
    BigInt::parse_bytes(value.as_bytes(), 10).ok_or_else(representation_invariant)
}

impl Decimal {
    fn into_scaled_down_string(mut self, target_scale: i64) -> Result<String, Error> {
        if !self.coefficient.is_zero() {
            if target_scale > self.scale {
                let difference = target_scale
                    .checked_sub(self.scale)
                    .ok_or_else(representation_invariant)?;
                self.coefficient *= power(10, difference.unsigned_abs());
            } else if target_scale < self.scale {
                let difference = self
                    .scale
                    .checked_sub(target_scale)
                    .ok_or_else(representation_invariant)?;
                // Ordinary signed BigInt division truncates toward zero (source Down).
                self.coefficient /= power(10, difference.unsigned_abs());
            }
        }
        self.scale = target_scale;
        self.signed_string()
    }

    fn signed_string(self) -> Result<String, Error> {
        // PHP computes signed-native scale+1 at the final padding boundary.
        self.scale.checked_add(1).ok_or_else(|| {
            numeric_error(
                ErrorKind::Type,
                "str_pad(): Argument #2 ($length) must be of type int, float given",
            )
        })?;
        let negative = self.coefficient.is_negative();
        let magnitude = self.absolute_string()?;
        Ok(if negative {
            format!("-{magnitude}")
        } else {
            magnitude
        })
    }

    fn absolute_string(self) -> Result<String, Error> {
        let digits = self.coefficient.abs().to_string();
        let scale = usize::try_from(self.scale).map_err(|_| representation_invariant())?;
        if scale == 0 {
            Ok(digits)
        } else if digits.len() > scale {
            let point = digits.len() - scale;
            Ok(format!("{}.{}", &digits[..point], &digits[point..]))
        } else {
            Ok(format!("0.{}{digits}", "0".repeat(scale - digits.len())))
        }
    }
}

fn invalid_format(value: &str) -> Error {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    let bytes = value.as_bytes();
    let mut escaped = String::new();
    for byte in &bytes[..bytes.len().min(40)] {
        match *byte {
            b'\t' => escaped.push_str("\\t"),
            b'\n' => escaped.push_str("\\n"),
            b'\r' => escaped.push_str("\\r"),
            b'\\' => escaped.push_str("\\\\"),
            b'"' => escaped.push_str("\\\""),
            0..=31 | 127..=255 => {
                escaped.push_str("\\x");
                escaped.push(char::from(HEX[usize::from(byte >> 4)]));
                escaped.push(char::from(HEX[usize::from(byte & 15)]));
            }
            _ => escaped.push(char::from(*byte)),
        }
    }
    if bytes.len() > 40 {
        escaped.push_str("...");
    }
    number_format(format!(
        "Value \"{escaped}\" does not represent a valid number."
    ))
}

fn exponent_too_large() -> Error {
    number_format("The exponent is too large to be represented as an integer.")
}
fn too_many_digits() -> Error {
    number_format(format!(
        "The number exceeds the maximum number of {} digits.",
        i64::MAX
    ))
}
fn number_format(message: impl Into<String>) -> Error {
    numeric_error(ErrorKind::NumberFormat, message)
}
fn numeric_error(kind: ErrorKind, message: impl Into<String>) -> Error {
    Error::from_parts(kind, message, "0", ErrorOrigin::External, None)
}
fn representation_invariant() -> Error {
    Error::from_parts(
        ErrorKind::External,
        "Internal exact decimal representation invariant failed",
        "decimal_invariant",
        ErrorOrigin::Infrastructure,
        None,
    )
}

pub(crate) fn integer_part(value: &str) -> Result<String, Error> {
    parse_text(value)?.into_scaled_down_string(0)
}
