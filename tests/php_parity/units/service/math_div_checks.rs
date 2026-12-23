//! Auxiliary Math.div contracts from independently captured pinned PHP outcomes.
//! Activated after immutable stock-SDK31 seal; never additional primary cases.
//! No arithmetic or expected output is computed by these tests.
use jwallet::{ErrorKind, ErrorOrigin, NumberInput, math::Math};

const OBSERVATIONS: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/docs/development/php-div-boundaries.json"
));

fn input(value: &serde_json::Value) -> NumberInput {
    match value["type"].as_str().unwrap() {
        "int" => NumberInput::Integer(value["value"].as_str().unwrap().parse().unwrap()),
        "string" => NumberInput::Text(value["value"].as_str().unwrap().to_owned()),
        "float64_bits" => NumberInput::LegacyFloat(f64::from_bits(
            u64::from_str_radix(value["value"].as_str().unwrap(), 16).unwrap(),
        )),
        unknown => panic!("unmapped actual PHP division input type {unknown}"),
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
        assert_eq!(case["method"], "div");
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
        let actual = math.div(
            input(&case["inputs"][0]),
            input(&case["inputs"][1]),
            requested_scale,
        );
        if let Some(thrown) = case.get("thrown") {
            let error = actual.expect_err("actual pinned PHP division throws for this input");
            let expected_kind = match thrown["class"].as_str().unwrap() {
                "Brick\\Math\\Exception\\NumberFormatException" => ErrorKind::NumberFormat,
                "Brick\\Math\\Exception\\RoundingNecessaryException" => {
                    ErrorKind::RoundingNecessary
                }
                // Source global PHP TypeError, independent of package exceptions.
                // Existing external Brick native-scale error carrier.
                "Brick\\Math\\Exception\\IntegerOverflowException" => ErrorKind::IntegerOverflow,
                // Actual external Brick zero-divisor class, distinct from rational parse errors.
                "Brick\\Math\\Exception\\DivisionByZeroException" => ErrorKind::DivisionByZero,
                "TypeError" => ErrorKind::Type,
                unknown => panic!("unmapped actual PHP division error class {unknown}"),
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
                "actual raw PHP division return for {id}"
            );
        }
    }
    assert_eq!(visited, selected);
}

#[laravel::test(app=crate::support::create_app)]
async fn div_baseline_readiness(_app: laravel::Application) {
    let math = resolved_math().await;
    let returned: String = math.div(0, 1, None).unwrap();
    assert!(!returned.is_empty());
    assert_eq!(math.compare(returned, 0).unwrap(), 0_i64);
}

#[laravel::test(app=crate::support::create_app)]
async fn div_original_six_raw_outputs(_app: laravel::Application) {
    check(
        &resolved_math().await,
        &[
            "primary_native_positive",
            "primary_native_negative",
            "primary_float_positive",
            "primary_float_negative",
            "primary_mixed_high_precision",
            "primary_high_precision_ratio",
        ],
        6,
    );
}

#[laravel::test(app=crate::support::create_app)]
async fn div_effective_scale_sign_down_and_unit_paths(_app: laravel::Application) {
    check(
        &resolved_math().await,
        &[
            "nonterminating_operation_default64",
            "nonterminating_operation_scale0",
            "nonterminating_operation_scale3",
            "constructor_scale2_default",
            "explicit_override_constructor",
            "constructor_negative_scale_clamped",
            "explicit_negative_scale_clamped",
            "native_min_scale_clamped",
            "negative_constructor_positive_override",
            "positive_down_not_half_up",
            "negative_down_not_floor",
            "halfway_down_positive",
            "halfway_down_negative",
            "negative_denominator",
            "both_negative",
            "negative_small_unsigned_zero",
            "zero_negative_divisor_scale4",
            "positive_one_matching_scale",
            "positive_one_different_target",
            "scaled_one_not_unit_shortcut",
            "zero_numerator_q_shift_bounded",
        ],
        21,
    );
}

#[laravel::test(app=crate::support::create_app)]
async fn div_unbounded_coefficients_and_terminating_rationals(_app: laravel::Application) {
    check(
        &resolved_math().await,
        &[
            "native_min_over_minus_one_unbounded",
            "native_max_thirds_scale20",
            "unbounded_1100_digit_quotient",
            "positive_exponents_beyond1000",
            "negative_exponents_beyond1000",
            "tiny_numerator_large_target_bounded",
            "terminating_rational_operands",
            "negative_rational_operands",
        ],
        8,
    );
}

#[laravel::test(app=crate::support::create_app)]
async fn div_legacy_float_precision14(_app: laravel::Application) {
    check(
        &resolved_math().await,
        &[
            "float_precision14_boundary",
            "float_tie_even_boundary",
            "float_scientific_trailing_zero",
            "float_smallest_subnormal",
            "float_max_divided_by_half_unbounded",
            "float_negative_zero",
            "float_text_precision_ratio",
        ],
        7,
    );
}

#[laravel::test(app=crate::support::create_app)]
async fn div_true_zero_divisors(_app: laravel::Application) {
    check(
        &resolved_math().await,
        &[
            "integer_zero_divisor",
            "zero_over_zero",
            "text_scaled_negative_zero_divisor",
            "float_negative_zero_divisor",
            "rational_zero_divisor",
            "huge_zero_divisor_precedes_scale_add",
            "zero_divisor_precedes_max_target",
        ],
        7,
    );
}

#[laravel::test(app=crate::support::create_app)]
async fn div_parser_and_error_precedence(_app: laravel::Application) {
    check(
        &resolved_math().await,
        &[
            "first_format_precedes_zero_divisor",
            "first_rational_precedes_zero_divisor",
            "second_rational_zero_denominator_is_parse_error",
            "second_nonterminating_rational_is_parse_error",
            "zero_numerator_still_parses_second",
            "first_format_precedes_second_rational",
            "first_rational_precedes_second_format",
            "first_inf_precedes_zero_divisor",
            "second_inf_is_parse_error",
            "second_negative_inf_is_parse_error",
            "first_nan_is_parse_error",
        ],
        11,
    );
}

#[laravel::test(app=crate::support::create_app)]
async fn div_safe_native_scale_and_final_type_paths(_app: laravel::Application) {
    check(
        &resolved_math().await,
        &[
            "zero_over_tiny_high_scale_safe0",
            "zero_over_tiny_scale_sum_max_safe1",
            "zero_numerator_scale_add_overflow",
            "nonzero_numerator_scale_add_overflow_before_padding",
            "scaled_one_scale_add_overflow_precedes_type",
            "positive_one_max_target_final_type",
            "nonunit_max_target_final_type",
            "first_format_precedes_scale_add_overflow",
            "invalid_divisor_expanded_size_before_division",
            "invalid_divisor_exponent_before_division",
        ],
        10,
    );
}

#[laravel::test(app=crate::support::create_app)]
async fn div_isolated_true_zero_divisor(_app: laravel::Application) {
    check(&resolved_math().await, &["integer_zero_divisor"], 1);
}

#[laravel::test(app=crate::support::create_app)]
async fn div_isolated_rational_zero_parse_error(_app: laravel::Application) {
    check(
        &resolved_math().await,
        &["second_rational_zero_denominator_is_parse_error"],
        1,
    );
}

#[laravel::test(app=crate::support::create_app)]
async fn div_isolated_nonterminating_rational_parse_error(_app: laravel::Application) {
    check(
        &resolved_math().await,
        &["second_nonterminating_rational_is_parse_error"],
        1,
    );
}

#[laravel::test(app=crate::support::create_app)]
async fn div_isolated_scale_add_overflow(_app: laravel::Application) {
    check(
        &resolved_math().await,
        &["zero_numerator_scale_add_overflow"],
        1,
    );
}

#[laravel::test(app=crate::support::create_app)]
async fn div_isolated_final_native_type(_app: laravel::Application) {
    check(
        &resolved_math().await,
        &["positive_one_max_target_final_type"],
        1,
    );
}

#[laravel::test(app=crate::support::numeric_hosts::create_scale_two_app)]
async fn div_configured_scale_two_interface(_app: laravel::Application) {
    let math = resolved_math().await;
    assert_eq!(math.div(1, 3, None).unwrap(), "0.33");
    assert_eq!(math.div(1, 3, Some(4)).unwrap(), "0.3333");
}
