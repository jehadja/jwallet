//! Auxiliary Math.floor contracts from independently retained pinned PHP outcomes.
//! Actual expected data only; these are never additional primary cases.
use jwallet::{ErrorKind, ErrorOrigin, NumberInput, math::Math};

const OBSERVATIONS: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/docs/development/php-floor-boundaries.json"
));

fn input(value: &serde_json::Value) -> NumberInput {
    match value["type"].as_str().unwrap() {
        "int" => NumberInput::Integer(value["value"].as_str().unwrap().parse().unwrap()),
        "string" => NumberInput::Text(value["value"].as_str().unwrap().to_owned()),
        "float64_bits" => NumberInput::LegacyFloat(f64::from_bits(
            u64::from_str_radix(value["value"].as_str().unwrap(), 16).unwrap(),
        )),
        unknown => panic!("unmapped actual PHP flooring input type {unknown}"),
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
        assert_eq!(case["method"], "floor");
        assert_eq!(case["inputs"].as_array().unwrap().len(), 1);
        let constructor_scale = case["constructor_scale"].as_i64().unwrap();
        // Direct constructors are only for explicit nondefault source-constructor probes.
        // Every default64 probe retains the actual registered interface/default host.
        let custom_math = (constructor_scale != 64).then(|| {
            let actual = std::sync::Arc::new(jwallet::math::MathService::new(constructor_scale));
            Math::from(actual as std::sync::Arc<dyn jwallet::math::MathOperations>)
        });
        let math = custom_math.as_ref().unwrap_or(default_math);
        assert_eq!(case["target_scale"], 0);
        let actual = math.floor(input(&case["inputs"][0]));
        if let Some(thrown) = case.get("thrown") {
            let error = actual.expect_err("actual pinned PHP flooring throws for this input");
            let expected_kind = match thrown["class"].as_str().unwrap() {
                "Brick\\Math\\Exception\\NumberFormatException" => ErrorKind::NumberFormat,
                "Brick\\Math\\Exception\\RoundingNecessaryException" => {
                    ErrorKind::RoundingNecessary
                }
                unknown => panic!("unmapped actual PHP flooring error class {unknown}"),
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
                "actual raw PHP flooring return for {id}"
            );
        }
    }
    assert_eq!(visited, selected);
}

#[laravel::test(app=crate::support::create_app)]
async fn floor_baseline_readiness(_app: laravel::Application) {
    let math = resolved_math().await;
    let returned: String = math.floor(0).unwrap();
    assert_eq!(returned, "0");
    assert_eq!(math.compare(returned, 0).unwrap(), 0_i64);
}

#[laravel::test(app=crate::support::create_app)]
async fn floor_original_thirteen_raw_outputs(_app: laravel::Application) {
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
async fn floor_signed_integer_and_fraction_boundaries(_app: laravel::Application) {
    check(
        &resolved_math().await,
        &[
            "native_zero",
            "native_max_exact",
            "native_min_exact",
            "positive_fraction_below_half",
            "positive_half",
            "positive_fraction_above_half",
            "negative_fraction_below_half",
            "negative_half",
            "negative_fraction_above_half",
            "positive_less_than_one",
            "negative_less_than_one_unsigned_zero",
            "positive_exact_decimal",
            "negative_exact_decimal",
            "negative_scaled_zero",
            "positive_tiny_fraction",
            "negative_tiny_fraction",
        ],
        16,
    );
}

#[laravel::test(app=crate::support::create_app)]
async fn floor_unbounded_coefficients_and_bounded_scales(_app: laravel::Application) {
    check(
        &resolved_math().await,
        &[
            "unbounded_1100_digit_carry",
            "unbounded_negative_1100_digit_fraction",
            "unbounded_native_min_minus_fraction",
            "positive_exponent_beyond1000",
            "positive_tiny_beyond1000",
            "negative_tiny_beyond1000",
            "scaled_zero_bounded1001",
        ],
        7,
    );
}

#[laravel::test(app=crate::support::create_app)]
async fn floor_legacy_float_precision14(_app: laravel::Application) {
    check(
        &resolved_math().await,
        &[
            "float_positive_near_next_integer_p14_rounds",
            "float_negative_near_integer_p14_erases_fraction",
            "float_precision14_long_fraction",
            "float_scientific_tiny_positive",
            "float_scientific_tiny_negative",
            "float_smallest_subnormal_positive",
            "float_smallest_subnormal_negative",
            "float_max_finite",
            "float_negative_max_finite",
            "float_negative_zero",
        ],
        10,
    );
}

#[laravel::test(app=crate::support::create_app)]
async fn floor_rational_conversion_before_flooring(_app: laravel::Application) {
    check(
        &resolved_math().await,
        &[
            "terminating_rational_positive",
            "terminating_rational_negative",
            "terminating_rational_integral",
            "rational_zero",
            "rational_nonterminating_base_error",
            "rational_zero_denominator_base_error",
        ],
        6,
    );
}

#[laravel::test(app=crate::support::create_app)]
async fn floor_configured_constructor_scale_ignored(_app: laravel::Application) {
    check(
        &resolved_math().await,
        &[
            "constructor_scale2_positive",
            "constructor_scale2_negative",
            "constructor_negative_ignored",
            "constructor_max_ignored",
        ],
        4,
    );
}

#[laravel::test(app=crate::support::create_app)]
async fn floor_format_and_nonfinite_errors(_app: laravel::Application) {
    check(
        &resolved_math().await,
        &[
            "invalid_empty",
            "invalid_dot",
            "invalid_leading_ascii_space",
            "invalid_trailing_newline",
            "invalid_underscore",
            "invalid_unicode_truncated_at40bytes",
            "float_nan_error",
            "float_inf_error",
            "float_minus_inf_error",
        ],
        9,
    );
}

#[laravel::test(app=crate::support::create_app)]
async fn floor_safe_parser_scale_limits(_app: laravel::Application) {
    check(
        &resolved_math().await,
        &[
            "zero_positive_max_exponent_safe_scale0",
            "positive_max_exponent_expanded_size_error",
            "negative_max_exponent_expanded_size_error",
            "negative_out_of_range_exponent_error",
        ],
        4,
    );
}

#[laravel::test(app=crate::support::create_app)]
async fn floor_isolated_malformed_input(_app: laravel::Application) {
    check(&resolved_math().await, &["invalid_dot"], 1);
}

#[laravel::test(app=crate::support::create_app)]
async fn floor_isolated_nonterminating_rational(_app: laravel::Application) {
    check(
        &resolved_math().await,
        &["rational_nonterminating_base_error"],
        1,
    );
}

#[laravel::test(app=crate::support::create_app)]
async fn floor_isolated_zero_rational_denominator(_app: laravel::Application) {
    check(
        &resolved_math().await,
        &["rational_zero_denominator_base_error"],
        1,
    );
}

#[laravel::test(app=crate::support::create_app)]
async fn floor_isolated_out_of_range_exponent(_app: laravel::Application) {
    check(
        &resolved_math().await,
        &["negative_out_of_range_exponent_error"],
        1,
    );
}

#[laravel::test(app=crate::support::numeric_hosts::create_scale_two_app)]
async fn floor_configured_scale_two_interface(_app: laravel::Application) {
    let math = resolved_math().await;
    assert_eq!(math.floor("1.001").unwrap(), "1");
    assert_eq!(math.floor("-1.001").unwrap(), "-2");
}
