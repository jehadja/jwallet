//! Auxiliary Math.round contracts from independently captured pinned PHP outcomes.
//! Expected data only; separate from the original primary scenarios.
use jwallet::{ErrorKind, ErrorOrigin, NumberInput, math::Math};

const OBSERVATIONS: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/docs/development/php-round-boundaries.json"
));

fn input(value: &serde_json::Value) -> NumberInput {
    match value["type"].as_str().unwrap() {
        "int" => NumberInput::Integer(value["value"].as_str().unwrap().parse().unwrap()),
        "string" => NumberInput::Text(value["value"].as_str().unwrap().to_owned()),
        "float64_bits" => NumberInput::LegacyFloat(f64::from_bits(
            u64::from_str_radix(value["value"].as_str().unwrap(), 16).unwrap(),
        )),
        unknown => panic!("unmapped actual PHP rounding input type {unknown}"),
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
        assert_eq!(case["method"], "round");
        assert_eq!(case["inputs"].as_array().unwrap().len(), 1);
        let constructor_scale = case["constructor_scale"].as_i64().unwrap();
        // Direct constructors are only for explicit nondefault source-constructor probes.
        // Every default64 probe retains the actual registered interface/default host.
        let custom_math = (constructor_scale != 64).then(|| {
            let actual = std::sync::Arc::new(jwallet::math::MathService::new(constructor_scale));
            Math::from(actual as std::sync::Arc<dyn jwallet::math::MathOperations>)
        });
        let math = custom_math.as_ref().unwrap_or(default_math);
        // PHP omission maps explicitly to precision0 in the existing Rust API.
        let precision = case["effective_precision"].as_i64().unwrap();
        let actual = math.round(input(&case["inputs"][0]), precision);
        if let Some(thrown) = case.get("thrown") {
            let error = actual.expect_err("actual pinned PHP rounding throws for this input");
            let expected_kind = match thrown["class"].as_str().unwrap() {
                "Brick\\Math\\Exception\\NumberFormatException" => ErrorKind::NumberFormat,
                "Brick\\Math\\Exception\\RoundingNecessaryException" => {
                    ErrorKind::RoundingNecessary
                }
                // External Brick carrier was activated inertly by SA.
                // The neutral Round baseline constructs no negative-precision error.
                "Brick\\Math\\Exception\\InvalidArgumentException" => {
                    ErrorKind::NumericInvalidArgument
                }
                "TypeError" => ErrorKind::Type,
                unknown => panic!("unmapped actual PHP rounding error class {unknown}"),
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
                "actual raw PHP rounding return for {id}"
            );
        }
    }
    assert_eq!(visited, selected);
}

#[laravel::test(app=crate::support::create_app)]
async fn round_baseline_readiness(_app: laravel::Application) {
    let math = resolved_math().await;
    let returned: String = math.round(0, 0).unwrap();
    assert_eq!(returned, "0");
    assert_eq!(math.compare(returned, 0).unwrap(), 0_i64);
}

#[laravel::test(app=crate::support::create_app)]
async fn round_original_thirteen_default_precision(_app: laravel::Application) {
    check(
        &resolved_math().await,
        &[
            "primary_native_positive",
            "primary_scaled_integral_text",
            "primary_positive_float_epsilon",
            "primary_positive_float_point4",
            "primary_positive_float_point5",
            "primary_positive_float_point6",
            "primary_positive_high_precision_text",
            "primary_native_negative",
            "primary_negative_float_epsilon",
            "primary_negative_float_point4",
            "primary_negative_float_point5",
            "primary_negative_float_point6",
            "primary_negative_high_precision_text",
        ],
        13,
    );
}

#[laravel::test(app=crate::support::create_app)]
async fn round_sign_ties_padding_and_explicit_precision(_app: laravel::Application) {
    check(
        &resolved_math().await,
        &[
            "native_zero",
            "native_max_exact",
            "native_min_exact",
            "positive_half_even_neighbor",
            "negative_half_even_neighbor",
            "positive_half_odd_neighbor",
            "negative_half_odd_neighbor",
            "positive_half_below_one",
            "negative_half_below_one",
            "positive_below_half",
            "negative_below_half_unsigned_zero",
            "positive_above_half",
            "negative_above_half",
            "positive_scale2_below_half",
            "positive_scale2_half",
            "negative_scale2_half",
            "negative_scale2_below_half",
            "positive_scale2_above_half",
            "negative_scale2_above_half",
            "positive_carry_scale2",
            "negative_carry_scale2",
            "scale2_positive_padding",
            "scale2_negative_padding",
            "scale2_zero_padding",
            "same_scale_positive_one_shortcut",
            "explicit_zero_precision",
        ],
        26,
    );
}

#[laravel::test(app=crate::support::create_app)]
async fn round_unbounded_exact_coefficients_and_scales(_app: laravel::Application) {
    check(
        &resolved_math().await,
        &[
            "unbounded_1100_digit_positive_half",
            "unbounded_1100_digit_negative_half",
            "unbounded_native_max_fraction_half",
            "unbounded_native_min_fraction_half",
            "native_min_precision2_padding",
            "positive_exponent_beyond1000",
            "tiny_positive_scale1001_half",
            "tiny_negative_scale1001_half",
            "long_fraction_precision1001",
        ],
        9,
    );
}

#[laravel::test(app=crate::support::create_app)]
async fn round_legacy_float_precision14(_app: laravel::Application) {
    check(
        &resolved_math().await,
        &[
            "float_half_erased_by_binary_naive_scaling",
            "float_precision2_2675",
            "float_precision2_negative2675",
            "float_binary_expression_point2_plus_point105",
            "float_positive_below_half_p14_becomes_half",
            "float_negative_below_half_p14_becomes_half",
            "float_positive2_below_half_p14_becomes_half",
            "float_negative2_below_half_p14_becomes_half",
            "float_long_precision14",
            "float_scientific_positive_exact_padding",
            "float_scientific_negative_exact_padding",
            "float_subnormal_positive_precision336",
            "float_subnormal_negative_precision336",
            "float_max_finite",
            "float_negative_zero_precision2",
        ],
        15,
    );
}

#[laravel::test(app=crate::support::create_app)]
async fn round_rational_parse_before_rounding(_app: laravel::Application) {
    check(
        &resolved_math().await,
        &[
            "terminating_rational_positive_half",
            "terminating_rational_negative_half",
            "terminating_rational_integral",
            "rational_zero",
            "rational_nonterminating_base_error",
            "rational_zero_denominator_base_error",
        ],
        6,
    );
}

#[laravel::test(app=crate::support::create_app)]
async fn round_configured_constructor_scale_ignored(_app: laravel::Application) {
    check(
        &resolved_math().await,
        &[
            "constructor_scale2_default_precision",
            "constructor_scale2_explicit_precision",
            "constructor_negative_ignored",
            "constructor_max_ignored",
        ],
        4,
    );
}

#[laravel::test(app=crate::support::create_app)]
async fn round_negative_precision_and_parse_priority(_app: laravel::Application) {
    check(
        &resolved_math().await,
        &[
            "valid_negative_precision",
            "valid_min_native_precision",
            "valid_zero_negative_precision",
            "malformed_base_precedes_negative_precision",
            "nonterminating_base_precedes_negative_precision",
            "nonfinite_base_precedes_negative_precision",
        ],
        6,
    );
}

#[laravel::test(app=crate::support::create_app)]
async fn round_format_and_nonfinite_errors(_app: laravel::Application) {
    check(
        &resolved_math().await,
        &[
            "invalid_empty",
            "invalid_dot",
            "invalid_leading_space",
            "invalid_trailing_newline",
            "invalid_underscore",
            "invalid_unicode40byte_cut",
            "float_nan_error",
            "float_inf_error",
            "float_minus_inf_error",
        ],
        9,
    );
}

#[laravel::test(app=crate::support::create_app)]
async fn round_safe_precision_and_parser_boundaries(_app: laravel::Application) {
    check(
        &resolved_math().await,
        &[
            "zero_max_precision_final_type",
            "zero_high_scale_max_precision_final_type",
            "malformed_base_precedes_max_precision",
            "zero_positive_max_exponent_safe",
            "positive_max_exponent_expanded_size_error",
            "negative_max_exponent_expanded_size_error",
            "negative_out_of_range_exponent_error",
        ],
        7,
    );
}

#[laravel::test(app=crate::support::create_app)]
async fn round_isolated_malformed_base(_app: laravel::Application) {
    check(&resolved_math().await, &["invalid_dot"], 1);
}

#[laravel::test(app=crate::support::create_app)]
async fn round_isolated_rational_zero_denominator(_app: laravel::Application) {
    check(
        &resolved_math().await,
        &["rational_zero_denominator_base_error"],
        1,
    );
}

#[laravel::test(app=crate::support::create_app)]
async fn round_isolated_nonterminating_rational(_app: laravel::Application) {
    check(
        &resolved_math().await,
        &["rational_nonterminating_base_error"],
        1,
    );
}

#[laravel::test(app=crate::support::create_app)]
async fn round_isolated_negative_precision(_app: laravel::Application) {
    check(&resolved_math().await, &["valid_negative_precision"], 1);
}

#[laravel::test(app=crate::support::create_app)]
async fn round_isolated_negative_precision_parse_priority(_app: laravel::Application) {
    check(
        &resolved_math().await,
        &["malformed_base_precedes_negative_precision"],
        1,
    );
}

#[laravel::test(app=crate::support::create_app)]
async fn round_isolated_final_native_type(_app: laravel::Application) {
    check(
        &resolved_math().await,
        &["zero_max_precision_final_type"],
        1,
    );
}

#[laravel::test(app=crate::support::numeric_hosts::create_scale_two_app)]
async fn round_configured_scale_two_interface(_app: laravel::Application) {
    let math = resolved_math().await;
    assert_eq!(math.round("1.234", 0).unwrap(), "1");
    assert_eq!(math.round("1.235", 2).unwrap(), "1.24");
}
