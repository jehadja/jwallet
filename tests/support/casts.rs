//! Assertion-boundary helpers for the finite, in-range B1 PHP cast cases.
//! These do not implement wallet arithmetic or general PHP cast behavior.

/// Cast a supported signed plain-decimal output as PHP's 64-bit integer boundary.
pub fn php_int(value: &str) -> i64 {
    let unsigned = value.strip_prefix(['-', '+']).unwrap_or(value);
    let mut parts = unsigned.split('.');
    let integer = parts.next().expect("integer component");
    let fraction = parts.next();
    assert!(
        !integer.is_empty()
            && integer.bytes().all(|byte| byte.is_ascii_digit())
            && fraction.is_none_or(|text| text.bytes().all(|byte| byte.is_ascii_digit()))
            && parts.next().is_none(),
        "unsupported PHP integer output cast: {value}"
    );
    value
        .split('.')
        .next()
        .expect("integer component")
        .parse()
        .unwrap_or_else(|_| panic!("PHP integer output cast outside supported i64 range: {value}"))
}

/// Cast a finite numeric output to the same IEEE-754 boundary used by PHP.
pub fn php_float(value: &str) -> f64 {
    let parsed: f64 = value
        .parse()
        .unwrap_or_else(|_| panic!("unsupported PHP float output cast: {value}"));
    assert!(
        parsed.is_finite(),
        "nonfinite PHP float output cast: {value}"
    );
    let mantissa = value.split(['e', 'E']).next().expect("float mantissa");
    assert!(
        parsed != 0.0 || !mantissa.bytes().any(|byte| matches!(byte, b'1'..=b'9')),
        "PHP float output cast underflows supported finite range: {value}"
    );
    parsed
}

#[cfg(test)]
mod support_checks {
    use super::{php_float, php_int};

    #[test]
    fn integer_output_cast_truncates_fraction_toward_zero() {
        assert_eq!(php_int("123.000000000000000000"), 123);
        assert_eq!(php_int("-3.660000000000000000"), -3);
        assert_eq!(php_int("0.20"), 0);
    }

    #[test]
    fn integer_output_cast_preserves_php_64_bit_limits() {
        assert_eq!(php_int("-9223372036854775808"), i64::MIN);
        assert_eq!(php_int("9223372036854775807"), i64::MAX);
    }

    #[test]
    fn float_output_cast_matches_observed_php_ieee754_values() {
        assert_eq!(php_float("123.11").to_bits(), 0x405e_c70a_3d70_a3d7);
        assert_eq!(
            php_float("0.24223602484472").to_bits(),
            0x3fcf_0197_0e4f_80ba
        );
        assert_eq!(php_float("1e-36").to_bits(), 0x3875_4484_932d_2e72);
    }

    #[test]
    fn float_output_cast_preserves_observed_negative_zero() {
        assert_eq!(php_float("-0.0").to_bits(), 0x8000_0000_0000_0000);
    }

    #[test]
    fn unsupported_integer_inputs_fail_explicitly() {
        for input in ["hello", "1.2.3", "9223372036854775808", "1e20"] {
            assert!(
                std::panic::catch_unwind(|| php_int(input)).is_err(),
                "{input}"
            );
        }
    }

    #[test]
    fn nonfinite_or_invalid_float_inputs_fail_explicitly() {
        for input in ["hello", "NaN", "inf", "1e9999"] {
            assert!(
                std::panic::catch_unwind(|| php_float(input)).is_err(),
                "{input}"
            );
        }
    }
}
