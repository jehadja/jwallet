//! Explicit matcher/cast boundaries for the pinned suite, not general PHP emulation.

/// All pinned English patterns contain only ASCII letters/digits/spaces.
/// Reject other patterns rather than silently changing unescaped PCRE semantics.
pub fn php_message_strict_pattern(expected: &str, actual: &str) -> bool {
    assert!(
        !expected.is_empty()
            && expected
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || byte == b' '),
        "unsupported source PCRE pattern: {expected}"
    );
    actual == expected || actual.strip_suffix('\n') == Some(expected)
}

/// Only finite native outputs within PHP's signed 64-bit cast range are supported.
pub fn php_number_int(value: jwallet::NumberInput) -> i64 {
    match value {
        jwallet::NumberInput::Integer(value) => value,
        jwallet::NumberInput::Text(value) => super::php_int(&value),
        jwallet::NumberInput::LegacyFloat(value) => {
            let integer = value.trunc();
            assert!(
                integer.is_finite()
                    && (-9_223_372_036_854_775_808.0..9_223_372_036_854_775_808.0)
                        .contains(&integer),
                "unsupported PHP native float integer cast: {value}"
            );
            integer as i64
        }
    }
}

/// The actual wallet balance output is an integer string; never narrow its range.
pub fn php_integer_balance_is_positive(actual: &str) -> bool {
    let digits = actual.strip_prefix(['-', '+']).unwrap_or(actual);
    assert!(
        !digits.is_empty() && digits.bytes().all(|byte| byte.is_ascii_digit()),
        "unsupported integer balance observation: {actual}"
    );
    !actual.starts_with('-') && digits.bytes().any(|byte| byte != b'0')
}

#[cfg(test)]
mod support_checks {
    use super::*;

    #[test]
    fn source_plain_message_pattern_preserves_pcre_final_lf() {
        assert!(php_message_strict_pattern(
            "Wallet is empty",
            "Wallet is empty"
        ));
        assert!(php_message_strict_pattern(
            "Wallet is empty",
            "Wallet is empty\n"
        ));
        assert!(!php_message_strict_pattern(
            "Wallet is empty",
            "Wallet is empty\r\n"
        ));
        assert!(!php_message_strict_pattern(
            "Wallet is empty",
            "Wallet is empty\n\n"
        ));
        assert!(!php_message_strict_pattern(
            "Wallet is empty",
            "prefix Wallet is empty"
        ));
    }

    #[test]
    fn positive_balance_predicate_keeps_unbounded_original_string_domain() {
        assert!(php_integer_balance_is_positive(&"9".repeat(4096)));
        assert!(php_integer_balance_is_positive("+0001"));
        assert!(!php_integer_balance_is_positive(&format!(
            "-{}",
            "9".repeat(4096)
        )));
        for value in ["0", "-0", "0000"] {
            assert!(!php_integer_balance_is_positive(value));
        }
    }
    #[test]
    fn positive_balance_predicate_rejects_unsupported_output_grammar() {
        for value in ["", "1x", "1.00", "1e2"] {
            assert!(std::panic::catch_unwind(|| php_integer_balance_is_positive(value)).is_err());
        }
    }

    #[test]
    fn unsupported_regex_patterns_are_never_silently_literalized() {
        assert!(
            std::panic::catch_unwind(|| php_message_strict_pattern("price.*", "price99")).is_err()
        );
    }

    #[test]
    fn native_number_cast_preserves_types_and_checked_float_truncation() {
        assert_eq!(php_number_int(jwallet::NumberInput::Integer(123)), 123);
        assert_eq!(
            php_number_int(jwallet::NumberInput::Text("-3.66".into())),
            -3
        );
        assert_eq!(
            php_number_int(jwallet::NumberInput::LegacyFloat(123.99)),
            123
        );
        assert_eq!(
            php_number_int(jwallet::NumberInput::LegacyFloat(-123.99)),
            -123
        );
        assert_eq!(php_number_int(jwallet::NumberInput::LegacyFloat(-0.0)), 0);
        assert_eq!(
            php_number_int(jwallet::NumberInput::LegacyFloat(
                9_223_372_036_854_774_784.0
            )),
            9_223_372_036_854_774_784
        );
    }

    #[test]
    fn unsupported_native_number_casts_fail_instead_of_saturating() {
        for value in [
            f64::NAN,
            f64::INFINITY,
            9_223_372_036_854_775_808.0,
            -9_223_372_036_854_777_856.0,
        ] {
            assert!(
                std::panic::catch_unwind(|| php_number_int(jwallet::NumberInput::LegacyFloat(
                    value
                )))
                .is_err()
            );
        }
    }
}
