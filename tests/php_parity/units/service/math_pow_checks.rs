//! Auxiliary Math.pow contracts from independently captured pinned PHP outcomes.
//! Activated after immutable patched-SDK32 seal; never additional primary cases.
use jwallet::{ErrorKind, ErrorOrigin, NumberInput, math::Math};

const OBSERVATIONS: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/docs/development/php-pow-boundaries.json"
));

fn input(value: &serde_json::Value) -> NumberInput {
    match value["type"].as_str().unwrap() {
        "int" => NumberInput::Integer(value["value"].as_str().unwrap().parse().unwrap()),
        "string" => NumberInput::Text(value["value"].as_str().unwrap().to_owned()),
        "float64_bits" => NumberInput::LegacyFloat(f64::from_bits(
            u64::from_str_radix(value["value"].as_str().unwrap(), 16).unwrap(),
        )),
        unknown => panic!("unmapped actual PHP power input type {unknown}"),
    }
}

async fn resolved_math() -> Math {
    Math::from(
        laravel::resolve::<dyn jwallet::math::MathOperations>()
            .await
            .unwrap(),
    )
}

fn check(default_math: &Math, selected_ids: &[&str], expected_count: usize) {
    assert!(!selected_ids.is_empty());
    assert_eq!(selected_ids.len(), expected_count);
    let selected: std::collections::BTreeSet<_> = selected_ids.iter().copied().collect();
    assert_eq!(selected.len(), selected_ids.len());
    let observations: serde_json::Value = serde_json::from_str(OBSERVATIONS).unwrap();
    let mut visited = std::collections::BTreeSet::new();
    for case in observations["cases"].as_array().unwrap() {
        let id = case["id"].as_str().unwrap();
        if !selected.contains(id) {
            continue;
        }
        assert!(visited.insert(id));
        assert_eq!(case["method"], "pow");
        assert_eq!(case["inputs"].as_array().unwrap().len(), 2);
        let constructor_scale = case["constructor_scale"].as_i64().unwrap();
        // Direct constructors are only for explicit nondefault source-constructor probes.
        // Every default64 probe retains the actual registered interface/default host.
        let custom_math = (constructor_scale != 64).then(|| {
            let actual = std::sync::Arc::new(jwallet::math::MathService::new(constructor_scale));
            Math::from(actual as std::sync::Arc<dyn jwallet::math::MathOperations>)
        });
        let math = custom_math.as_ref().unwrap_or(default_math);
        let requested_scale = if case["requested_scale"].is_null() {
            None
        } else {
            Some(case["requested_scale"].as_i64().unwrap())
        };
        let actual = math.pow(
            input(&case["inputs"][0]),
            input(&case["inputs"][1]),
            requested_scale,
        );
        if let Some(thrown) = case.get("thrown") {
            let error = actual.expect_err("actual pinned PHP power throws for this input");
            let expected_kind = match thrown["class"].as_str().unwrap() {
                "Brick\\Math\\Exception\\NumberFormatException" => ErrorKind::NumberFormat,
                "Brick\\Math\\Exception\\RoundingNecessaryException" => {
                    ErrorKind::RoundingNecessary
                }
                // Source global PHP TypeError, independent of package exceptions.
                // Existing external Brick native-scale error carrier.
                "Brick\\Math\\Exception\\IntegerOverflowException" => ErrorKind::IntegerOverflow,
                "TypeError" => ErrorKind::Type,
                unknown => panic!("unmapped actual PHP power error class {unknown}"),
            };
            assert_eq!(error.kind(), expected_kind, "source case {id}");
            assert_eq!(error.origin(), ErrorOrigin::External, "source case {id}");
            assert_eq!(thrown["code"]["type"], "int");
            assert_eq!(
                error.code(),
                thrown["code"]["value"].as_str().unwrap(),
                "source case {id}"
            );
            assert_eq!(
                error.message(),
                thrown["message"].as_str().unwrap(),
                "source case {id}"
            );
            assert!(thrown["previous"].is_null());
            assert!(error.previous().is_none(), "source case {id}");
        } else {
            assert_eq!(case["returned"]["type"], "string");
            assert_eq!(
                actual.unwrap(),
                case["returned"]["value"].as_str().unwrap(),
                "actual raw PHP power return for {id}"
            );
        }
    }
    assert_eq!(visited, selected);
}

#[laravel::test(app=crate::support::create_app)]
async fn pow_baseline_readiness(_app: laravel::Application) {
    let math = resolved_math().await;
    let returned: String = math.pow(0, 1, None).unwrap();
    assert!(!returned.is_empty());
    assert_eq!(math.compare(returned, 0).unwrap(), 0_i64);
}

#[laravel::test(app=crate::support::create_app)]
async fn pow_original_six_raw_outputs(_app: laravel::Application) {
    check(
        &resolved_math().await,
        &[
            "primary_native_positive",
            "primary_native_negative",
            "primary_float_positive",
            "primary_float_negative",
            "primary_high_precision_14",
            "primary_high_precision_6",
        ],
        6,
    );
}

#[laravel::test(app=crate::support::create_app)]
async fn pow_target_scale_sign_and_power_shortcuts(_app: laravel::Application) {
    check(
        &resolved_math().await,
        &[
            "constructor_scale2_default",
            "explicit_override_constructor",
            "constructor_negative_scale_clamped",
            "explicit_negative_scale_clamped",
            "native_min_scale_clamped",
            "negative_constructor_positive_override",
            "positive_down_not_half_up",
            "negative_down_not_floor",
            "zero_exponent_is_one",
            "zero_to_zero_is_one",
            "negative_native_exponent_clamps_zero",
            "native_min_exponent_clamps_zero",
            "one_exponent_retains_base_scale_until_target",
            "zero_base_positive_exponent",
            "negative_base_even_exponent",
            "negative_tiny_result_unsigned_zero",
        ],
        16,
    );
}

#[laravel::test(app=crate::support::create_app)]
async fn pow_unbounded_coefficients_and_rational_bases(_app: laravel::Application) {
    check(
        &resolved_math().await,
        &[
            "unbounded_native_min_squared",
            "unbounded_1100_digit_squared",
            "unbounded_two_to400",
            "positive_exponent_beyond1000",
            "negative_exponent_beyond1000",
            "terminating_rational_base",
            "negative_rational_base",
        ],
        7,
    );
}

#[laravel::test(app=crate::support::create_app)]
async fn pow_base_float_precision14(_app: laravel::Application) {
    check(
        &resolved_math().await,
        &[
            "base_float_precision14",
            "base_float_scientific_trailing_zero",
            "base_float_smallest_subnormal_squared",
            "base_float_max_squared",
            "base_float_negative_zero",
        ],
        5,
    );
}

#[laravel::test(app=crate::support::create_app)]
async fn pow_native_float_exponent_cast(_app: laravel::Application) {
    check(
        &resolved_math().await,
        &[
            "exponent_float_truncates_fraction",
            "exponent_float_negative_clamps_zero",
            "exponent_float_before_precision14_rounding",
            "exponent_float_nan_cast_zero",
            "exponent_float_inf_cast_zero",
            "exponent_float_minus_inf_cast_zero",
            "exponent_float_negative_zero",
            "negative_float_below_min_wraps_positive",
        ],
        8,
    );
}

#[laravel::test(app=crate::support::create_app)]
async fn pow_native_string_exponent_cast(_app: laravel::Application) {
    check(
        &resolved_math().await,
        &[
            "exponent_text_fraction_truncates",
            "exponent_text_scientific",
            "exponent_text_prefix_junk",
            "exponent_text_whitespace",
            "exponent_text_nonnumeric_zero",
            "exponent_text_empty_zero",
            "exponent_text_dot_zero",
            "exponent_text_rational_prefix",
            "exponent_text_zero_denominator_not_parse_error",
            "exponent_text_nonterminating_not_parse_error",
            "exponent_text_negative_zero_clamp",
            "exponent_text_non_numeric_hex_zero",
            "exponent_text_exact_integer_beyond53bits",
            "exponent_text_decimal_rounds_beyond53bits",
            "exponent_text_scientific_rounds_beyond53bits",
            "exponent_text_decimal_rounds_to_max_boundary",
            "exponent_text_trailing_e_prefix_is_integer",
            "exponent_text_null_byte_ends_prefix",
            "text_nbsp_prefix_is_not_ascii_whitespace",
        ],
        19,
    );
}

#[laravel::test(app=crate::support::create_app)]
async fn pow_base_parser_and_error_precedence(_app: laravel::Application) {
    check(
        &resolved_math().await,
        &[
            "first_format_precedes_zero_exponent",
            "first_rational_precedes_zero_exponent",
            "first_zero_denominator_is_parse_error",
            "first_inf_precedes_nonnumeric_exponent",
            "first_minus_inf_is_parse_error",
            "first_nan_is_parse_error",
            "first_format_precedes_native_scale_overflow",
            "invalid_base_expanded_size_before_power",
            "invalid_base_exponent_before_power",
        ],
        9,
    );
}

#[laravel::test(app=crate::support::create_app)]
async fn pow_safe_scale_overflow_and_native_boundaries(_app: laravel::Application) {
    check(
        &resolved_math().await,
        &[
            "huge_scale_zero_exp0_shortcut",
            "huge_scale_zero_exp1_shortcut",
            "huge_scale_zero_exp2_overflow",
            "huge_scale_nonzero_exp0_shortcut",
            "huge_scale_nonzero_exp2_overflow",
            "native_max_exp_scale2_overflow",
            "text_max_exp_scale2_overflow",
            "text_above_max_saturates_then_overflow",
            "text_1e20_saturates_then_overflow",
            "float_1e20_native_wrap_then_overflow",
            "float_2pow62_scale10_overflow",
            "float_2pow63_wraps_min_then_clamps",
            "float_max_native_cast_zero",
            "text_negative_overflow_saturates_then_clamps",
            "zero_exp2_max_target_final_type",
            "zero_exp1_max_target_final_type",
            "scale_overflow_precedes_max_target_type",
        ],
        17,
    );
}

#[laravel::test(app=crate::support::create_app)]
async fn pow_isolated_number_format(_app: laravel::Application) {
    check(
        &resolved_math().await,
        &["first_format_precedes_zero_exponent"],
        1,
    );
}

#[laravel::test(app=crate::support::create_app)]
async fn pow_isolated_rational_zero_parse_error(_app: laravel::Application) {
    check(
        &resolved_math().await,
        &["first_zero_denominator_is_parse_error"],
        1,
    );
}

#[laravel::test(app=crate::support::create_app)]
async fn pow_isolated_nonterminating_base_parse_error(_app: laravel::Application) {
    check(
        &resolved_math().await,
        &["first_rational_precedes_zero_exponent"],
        1,
    );
}

#[laravel::test(app=crate::support::create_app)]
async fn pow_isolated_scale_multiplication_overflow(_app: laravel::Application) {
    check(
        &resolved_math().await,
        &["huge_scale_zero_exp2_overflow"],
        1,
    );
}

#[laravel::test(app=crate::support::create_app)]
async fn pow_isolated_final_native_type(_app: laravel::Application) {
    check(
        &resolved_math().await,
        &["zero_exp2_max_target_final_type"],
        1,
    );
}

#[laravel::test(app=crate::support::numeric_hosts::create_scale_two_app)]
async fn pow_configured_scale_two_interface(_app: laravel::Application) {
    let math = resolved_math().await;
    assert_eq!(math.pow("1.234", 2, None).unwrap(), "1.52");
    assert_eq!(math.pow("1.234", 2, Some(4)).unwrap(), "1.5227");
}
