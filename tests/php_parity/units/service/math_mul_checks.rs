//! Auxiliary Math.mul contracts from independently captured pinned PHP outcomes.
//! Activated after reviewed scope; never additional original primary cases.
//! No arithmetic or expected output is computed by these tests.
use jwallet::{ErrorKind, ErrorOrigin, NumberInput, math::Math};

const OBSERVATIONS: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/docs/development/php-mul-boundaries.json"
));

fn input(value: &serde_json::Value) -> NumberInput {
    match value["type"].as_str().unwrap() {
        "int" => NumberInput::Integer(value["value"].as_str().unwrap().parse().unwrap()),
        "string" => NumberInput::Text(value["value"].as_str().unwrap().to_owned()),
        "float64_bits" => NumberInput::LegacyFloat(f64::from_bits(
            u64::from_str_radix(value["value"].as_str().unwrap(), 16).unwrap(),
        )),
        unknown => panic!("unmapped actual PHP multiplication input type {unknown}"),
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
        assert_eq!(case["method"], "mul");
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
        let actual = math.mul(
            input(&case["inputs"][0]),
            input(&case["inputs"][1]),
            requested_scale,
        );
        if let Some(thrown) = case.get("thrown") {
            let error = actual.expect_err("actual pinned PHP multiplication throws for this input");
            let expected_kind = match thrown["class"].as_str().unwrap() {
                "Brick\\Math\\Exception\\NumberFormatException" => ErrorKind::NumberFormat,
                "Brick\\Math\\Exception\\RoundingNecessaryException" => {
                    ErrorKind::RoundingNecessary
                }
                // Source global PHP TypeError, independent of package exceptions.
                // Actual external Brick native-scale IntegerOverflow classification.
                "Brick\\Math\\Exception\\IntegerOverflowException" => ErrorKind::IntegerOverflow,
                "TypeError" => ErrorKind::Type,
                unknown => panic!("unmapped actual PHP multiplication error class {unknown}"),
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
                "actual raw PHP multiplication return for {id}"
            );
        }
    }
    assert_eq!(visited, selected);
}

#[laravel::test(app=crate::support::create_app)]
async fn mul_baseline_readiness(_app: laravel::Application) {
    let math = resolved_math().await;
    let returned: String = math.mul(0, 0, None).unwrap();
    assert!(!returned.is_empty());
    assert_eq!(math.compare(returned, 0).unwrap(), 0_i64);
}

#[laravel::test(app=crate::support::create_app)]
async fn mul_original_six_raw_outputs(_app: laravel::Application) {
    check(
        &resolved_math().await,
        &[
            "primary_native_positive",
            "primary_native_mixed_sign",
            "primary_float_product",
            "primary_float_mixed_sign",
            "primary_mixed_high_precision",
            "primary_high_precision_product",
        ],
        6,
    );
}

#[laravel::test(app=crate::support::create_app)]
async fn mul_scale_defaults_clamps_down_rounding_and_zero(_app: laravel::Application) {
    check(
        &resolved_math().await,
        &[
            "default_null_scale64",
            "explicit_zero_scale",
            "explicit_upscale",
            "constructor_scale2_default",
            "explicit_override_constructor",
            "constructor_negative_scale_clamped",
            "explicit_negative_scale_clamped",
            "native_min_scale_clamped",
            "negative_constructor_explicit_positive",
            "positive_down_not_half_up",
            "negative_down_not_floor",
            "negative_small_becomes_unsigned_zero",
            "product_before_truncation",
            "negative_product_before_truncation",
            "zero_preserves_requested_scale",
            "zero_sign_and_scale",
            "nonzero_right_zero_higher_scale",
            "nonzero_right_zero_lower_scale",
            "zero_left_nonzero_higher_scale",
            "zero_left_nonzero_lower_scale",
        ],
        20,
    );
}

#[laravel::test(app=crate::support::create_app)]
async fn mul_unbounded_integer_decimal_and_rational(_app: laravel::Application) {
    check(
        &resolved_math().await,
        &[
            "native_positive_product_unbounded",
            "native_negative_product_unbounded",
            "unbounded_1100_digit_product",
            "positive_exponents_beyond1000",
            "negative_exponents_beyond1000",
            "scale130_retained",
            "rational_sum_requested_scale",
            "negative_rational_sum",
            "rational_truncate_toward_zero",
        ],
        9,
    );
}

#[laravel::test(app=crate::support::create_app)]
async fn mul_legacy_float_precision14(_app: laravel::Application) {
    check(
        &resolved_math().await,
        &[
            "float_precision14_boundary",
            "float_tie_even_boundary",
            "float_scientific_trailing_zero",
            "float_smallest_subnormal",
            "float_max_finite_product_unbounded",
            "float_negative_zero",
            "float_text_exact_product",
        ],
        7,
    );
}

#[laravel::test(app=crate::support::create_app)]
async fn mul_safe_huge_zero_and_final_native_type_error_order(_app: laravel::Application) {
    check(
        &resolved_math().await,
        &[
            "huge_zero_left_safe_downscale",
            "huge_zero_right_safe_downscale",
            "maximum_target_zero_native_type_error_before_allocation",
            "max_constructor_explicit_zero_override",
            "first_parse_error_precedes_max_target",
            "second_parse_error_precedes_max_target",
        ],
        6,
    );
}

#[laravel::test(app=crate::support::create_app)]
async fn mul_parse_and_error_precedence(_app: laravel::Application) {
    check(
        &resolved_math().await,
        &[
            "first_zero_still_parses_invalid_second",
            "first_rounding_error_precedes_second_format",
            "first_format_precedes_second_rounding",
            "second_rational_rounding_not_down_truncation",
            "second_zero_denominator_number_format",
            "first_inf_precedes_second_format",
            "first_format_precedes_second_inf",
            "second_negative_inf",
            "first_nan",
            "invalid_expanded_zero_size",
            "invalid_exponent_before_second",
            "huge_zero_still_parses_invalid_second",
        ],
        12,
    );
}

#[laravel::test(app=crate::support::create_app)]
async fn mul_intermediate_scale_sum_and_unit_shortcuts(_app: laravel::Application) {
    check(
        &resolved_math().await,
        &[
            "scale_sum_overflow_zero_left",
            "scale_sum_overflow_zero_right",
            "scaled_one_does_not_bypass_overflow",
            "scale_sum_exact_max_zero_safe_downscale",
            "scale_zero_positive_one_left_shortcut",
            "scale_zero_positive_one_right_shortcut",
            "float_one_precision14_scale_zero_shortcut",
            "scale_sum_overflow_precedes_final_type",
        ],
        8,
    );
}

#[laravel::test(app=crate::support::create_app)]
async fn mul_isolated_first_format_error(_app: laravel::Application) {
    check(
        &resolved_math().await,
        &["first_format_precedes_second_rounding"],
        1,
    );
}

#[laravel::test(app=crate::support::create_app)]
async fn mul_isolated_second_nonterminating_rational(_app: laravel::Application) {
    check(
        &resolved_math().await,
        &["second_rational_rounding_not_down_truncation"],
        1,
    );
}

#[laravel::test(app=crate::support::create_app)]
async fn mul_isolated_maximum_target_native_type_error(_app: laravel::Application) {
    check(
        &resolved_math().await,
        &["maximum_target_zero_native_type_error_before_allocation"],
        1,
    );
}

#[laravel::test(app=crate::support::create_app)]
async fn mul_isolated_scale_sum_overflow(_app: laravel::Application) {
    check(&resolved_math().await, &["scale_sum_overflow_zero_left"], 1);
}

#[laravel::test(app=crate::support::numeric_hosts::create_scale_two_app)]
async fn mul_configured_scale_two_interface(_app: laravel::Application) {
    let math = resolved_math().await;
    assert_eq!(math.mul("1.234", "2.005", None).unwrap(), "2.47");
    assert_eq!(math.mul("1.234", "2.005", Some(4)).unwrap(), "2.4741");
}
