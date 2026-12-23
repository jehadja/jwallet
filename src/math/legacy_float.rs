//! Private PHP8.3 precision14 float boundary; arbitrary Text input is not accepted here.
use std::cmp::Ordering;

use num_bigint::BigInt;
use num_integer::Integer;

use crate::{Error, ErrorKind, ErrorOrigin};

pub(super) fn abs(value: f64) -> Result<String, Error> {
    let text = php_precision14_text(value);
    if matches!(text.as_str(), "NAN" | "INF" | "-INF") {
        return Err(Error::from_parts(
            ErrorKind::NumberFormat,
            format!("Value \"{text}\" does not represent a valid number."),
            "0",
            ErrorOrigin::External,
            None,
        ));
    }
    absolute_finite_float_text(&text)
}

/// PHP8.3 precision14 input casting, separate from wallet monetary rounding.
pub(super) fn php_precision14_text(value: f64) -> String {
    const PRECISION: i32 = 14;
    let bits = value.to_bits();
    let negative = bits >> 63 != 0;
    let exponent_bits = (bits >> 52) & 0x7ff;
    let fraction = bits & ((1_u64 << 52) - 1);
    if exponent_bits == 0x7ff {
        return if fraction != 0 {
            "NAN".to_owned()
        } else if negative {
            "-INF".to_owned()
        } else {
            "INF".to_owned()
        };
    }
    if exponent_bits == 0 && fraction == 0 {
        return if negative { "-0" } else { "0" }.to_owned();
    }

    let (mut numerator, mut denominator) = binary_ratio(exponent_bits, fraction);
    let mut exponent = decimal_exponent(&numerator, &denominator);
    let shift = PRECISION - 1 - exponent;
    if shift >= 0 {
        numerator *= power_of_ten(shift.unsigned_abs());
    } else {
        denominator *= power_of_ten(shift.unsigned_abs());
    }
    let (mut rounded, remainder) = numerator.div_rem(&denominator);
    match (remainder * 2_u8).cmp(&denominator) {
        Ordering::Greater => rounded += 1_u8,
        Ordering::Equal if rounded.is_odd() => rounded += 1_u8,
        _ => {}
    }
    // Carry can change notation at either threshold; choose notation only afterward.
    if rounded >= power_of_ten(PRECISION as u32) {
        rounded /= 10_u8;
        exponent += 1;
    }
    let mut digits = rounded.to_string();
    digits.truncate(digits.trim_end_matches('0').len());
    let mut text = if !(-4..PRECISION).contains(&exponent) {
        let fractional = if digits.len() == 1 { "0" } else { &digits[1..] };
        format!("{}.{}E{exponent:+}", &digits[..1], fractional)
    } else if exponent < 0 {
        format!("0.{}{digits}", "0".repeat((-exponent - 1) as usize))
    } else {
        let point = exponent as usize + 1;
        if point >= digits.len() {
            format!("{digits}{}", "0".repeat(point - digits.len()))
        } else {
            format!("{}.{}", &digits[..point], &digits[point..])
        }
    };
    if negative {
        text.insert(0, '-');
    }
    text
}

fn binary_ratio(exponent_bits: u64, fraction: u64) -> (BigInt, BigInt) {
    let (significand, binary_exponent) = if exponent_bits == 0 {
        (fraction, -1074)
    } else {
        ((1_u64 << 52) | fraction, exponent_bits as i32 - 1075)
    };
    let mut numerator = BigInt::from(significand);
    let mut denominator = BigInt::from(1_u8);
    if binary_exponent >= 0 {
        numerator <<= binary_exponent as usize;
    } else {
        denominator <<= binary_exponent.unsigned_abs() as usize;
    }
    (numerator, denominator)
}

fn decimal_exponent(numerator: &BigInt, denominator: &BigInt) -> i32 {
    if numerator >= denominator {
        let mut threshold = denominator * 10_u8;
        let mut exponent = 0;
        while numerator >= &threshold {
            threshold *= 10_u8;
            exponent += 1;
        }
        exponent
    } else {
        let mut scaled = numerator * 10_u8;
        let mut exponent = -1;
        while &scaled < denominator {
            scaled *= 10_u8;
            exponent -= 1;
        }
        exponent
    }
}

// This exponent is derived solely from finite binary64 and precision14, not source Text.
fn power_of_ten(exponent: u32) -> BigInt {
    BigInt::from(10_u8).pow(exponent)
}

/// Closed-input adapter for this module's finite formatter output, never arbitrary Text.
fn absolute_finite_float_text(text: &str) -> Result<String, Error> {
    let magnitude = text.strip_prefix('-').unwrap_or(text);
    let (mantissa, exponent) = if let Some((mantissa, exponent)) = magnitude.split_once('E') {
        (
            mantissa,
            exponent.parse::<i32>().map_err(|_| invalid_float_text())?,
        )
    } else {
        (magnitude, 0)
    };
    let fractional_digits = mantissa
        .split_once('.')
        .map_or(0, |(_, fraction)| fraction.len());
    let fractional_digits = i32::try_from(fractional_digits).map_err(|_| invalid_float_text())?;
    let scale = fractional_digits
        .checked_sub(exponent)
        .ok_or_else(invalid_float_text)?;
    let coefficient_text = mantissa.replace('.', "");
    let mut coefficient =
        BigInt::parse_bytes(coefficient_text.as_bytes(), 10).ok_or_else(invalid_float_text)?;
    if scale < 0 {
        coefficient *= power_of_ten(scale.unsigned_abs());
        return Ok(coefficient.to_string());
    }
    let digits = coefficient.to_string();
    let scale = usize::try_from(scale).map_err(|_| invalid_float_text())?;
    if scale == 0 {
        Ok(digits)
    } else if digits.len() > scale {
        let point = digits.len() - scale;
        Ok(format!("{}.{}", &digits[..point], &digits[point..]))
    } else {
        Ok(format!("0.{}{digits}", "0".repeat(scale - digits.len())))
    }
}

fn invalid_float_text() -> Error {
    Error::from_parts(
        ErrorKind::External,
        "Internal finite PHP float text invariant failed",
        "float_text_invariant",
        ErrorOrigin::Infrastructure,
        None,
    )
}

#[cfg(test)]
mod checks {
    use super::php_precision14_text;

    fn check_group(source: &str, group: Option<&str>, expected_count: usize) {
        let observations: serde_json::Value = serde_json::from_str(source).unwrap();
        let mut count = 0;
        for case in observations["cases"].as_array().unwrap() {
            if group.is_some_and(|group| case["group"].as_str() != Some(group)) {
                continue;
            }
            for input in case["inputs"].as_array().unwrap() {
                if input["type"] != "float64_bits" {
                    continue;
                }
                let bits = u64::from_str_radix(input["value"].as_str().unwrap(), 16).unwrap();
                let actual = php_precision14_text(f64::from_bits(bits));
                assert_eq!(
                    actual,
                    input["php_string_cast"].as_str().unwrap(),
                    "actual PHP raw text for {} / {bits:016x}",
                    case["id"]
                );
                count += 1;
            }
        }
        assert_eq!(count, expected_count);
    }

    const EARLIER: &str = include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/docs/architecture/php-numeric-characterization.json"
    ));
    const BOUNDARIES: &str = include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/docs/development/php-float-boundaries.json"
    ));

    #[test]
    fn prior_float_strings_and_signed_zero() {
        check_group(EARLIER, None, 7);
    }
    #[test]
    fn precision14_ties_and_carries() {
        check_group(BOUNDARIES, Some("precision14_ties_and_carries"), 18);
    }
    #[test]
    fn fixed_scientific_thresholds() {
        check_group(BOUNDARIES, Some("fixed_scientific_thresholds"), 9);
    }
    #[test]
    fn subnormal_normal_boundary() {
        check_group(BOUNDARIES, Some("subnormal_normal_boundary"), 6);
    }
    #[test]
    fn finite_overflow_boundary() {
        check_group(BOUNDARIES, Some("finite_overflow_boundary"), 3);
    }
    #[test]
    fn nonfinite_tokens() {
        check_group(BOUNDARIES, Some("nonfinite_error_taxonomy"), 5);
    }
    #[test]
    fn signed_zero_other_operations() {
        check_group(BOUNDARIES, Some("signed_zero_other_operations"), 6);
    }
    #[test]
    fn conversion_before_wallet_halfup() {
        check_group(BOUNDARIES, Some("conversion_before_wallet_halfup"), 6);
    }
    #[test]
    fn additional_error_inputs() {
        check_group(BOUNDARIES, Some("additional_error_taxonomy"), 5);
    }
}
