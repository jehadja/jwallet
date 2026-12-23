//! Auxiliary Formatter.floatValue contracts from retained pinned PHP outcomes.
//! Expected raw strings/errors are only the independently retained pinned PHP observations.
use jwallet::{ErrorKind, ErrorOrigin, NumberInput, formatter::Formatter};
const OBSERVATIONS: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/docs/development/php-formatter-float-value-boundaries.json"
));
fn input(value: &serde_json::Value) -> NumberInput {
    match value["type"].as_str().unwrap() {
        "int" => NumberInput::Integer(value["value"].as_str().unwrap().parse().unwrap()),
        "string" => NumberInput::Text(value["value"].as_str().unwrap().to_owned()),
        "float64_bits" => NumberInput::LegacyFloat(f64::from_bits(
            u64::from_str_radix(value["value"].as_str().unwrap(), 16).unwrap(),
        )),
        unknown => panic!("unmapped retained PHP input {unknown}"),
    }
}
async fn resolved_formatter() -> Formatter {
    Formatter::from(
        laravel::resolve::<dyn jwallet::formatter::FormatterOperations>()
            .await
            .unwrap(),
    )
}
fn check(formatter: &Formatter, selected_ids: &[&str], expected_count: usize) {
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
        assert_eq!(case["method"], "floatValue");
        assert_eq!(case["inputs"].as_array().unwrap().len(), 1);
        let actual = formatter.float_value(
            input(&case["inputs"][0]),
            case["decimal_places"].as_i64().unwrap(),
        );
        if let Some(thrown) = case.get("thrown") {
            let error = actual.expect_err("actual pinned PHP Formatter throws for this input");
            let kind = match thrown["class"].as_str().unwrap() {
                "Brick\\Math\\Exception\\NumberFormatException" => ErrorKind::NumberFormat,
                "Brick\\Math\\Exception\\RoundingNecessaryException" => {
                    ErrorKind::RoundingNecessary
                }
                "TypeError" => ErrorKind::Type,
                unknown => panic!("unmapped retained PHP Formatter error {unknown}"),
            };
            assert_eq!(error.kind(), kind, "source case {id}");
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
                "raw pinned PHP Formatter return for {id}"
            );
        }
    }
    assert_eq!(visited, selected);
}
#[laravel::test(app=crate::support::create_app)]
async fn float_value_baseline_readiness(_app: laravel::Application) {
    let formatter = resolved_formatter().await;
    let returned: String = formatter.float_value(0, 0).unwrap();
    assert_eq!(returned, "0");
}

#[laravel::test(app=crate::support::create_app)]
async fn float_value_original_two(_app: laravel::Application) {
    check(
        &resolved_formatter().await,
        &["primary_dp3", "primary_dp2"],
        2,
    );
}

#[laravel::test(app=crate::support::create_app)]
async fn float_value_integer_unscaled_and_padding(_app: laravel::Application) {
    check(
        &resolved_formatter().await,
        &[
            "zero_places0",
            "zero",
            "native_positive",
            "native_negative",
            "native_min",
            "native_max",
            "unscaled_one",
            "unscaled_negative_one",
            "negative_zero",
            "leading_zeros",
            "raw_trailing_integer_zero",
        ],
        11,
    );
}

#[laravel::test(app=crate::support::create_app)]
async fn float_value_exact_integer_conversion(_app: laravel::Application) {
    check(
        &resolved_formatter().await,
        &[
            "decimal_integral",
            "negative_decimal_integral",
            "decimal_zero_integral",
            "scientific_integral",
            "scientific_integral_fraction",
            "decimal_fraction_error",
            "negative_decimal_fraction_error",
            "scientific_fraction_error",
            "tiny_nonzero_error",
            "trailing_dot_integer",
        ],
        10,
    );
}

#[laravel::test(app=crate::support::create_app)]
async fn float_value_rational_integer_conversion(_app: laravel::Application) {
    check(
        &resolved_formatter().await,
        &[
            "rational_integral",
            "rational_negative_integral",
            "rational_zero",
            "rational_terminating_nonintegral",
            "rational_nonterminating",
            "rational_signed_zero",
        ],
        6,
    );
}

#[laravel::test(app=crate::support::create_app)]
async fn float_value_legacy_float_p14_integer_conversion(_app: laravel::Application) {
    check(
        &resolved_formatter().await,
        &[
            "float_integral",
            "float_near_integer_rounds",
            "float_negative_near_integer_rounds",
            "float_fraction_error",
            "float_tiny_error",
            "float_subnormal_error",
            "float_binary_expression_error",
            "float_scientific_large",
            "float_max",
            "float_negative_zero",
        ],
        10,
    );
}

#[laravel::test(app=crate::support::create_app)]
async fn float_value_negative_places_clamp(_app: laravel::Application) {
    check(
        &resolved_formatter().await,
        &[
            "negative_places_positive",
            "negative_places_negative",
            "min_places",
            "negative_places_nonintegral_error",
        ],
        4,
    );
}

#[laravel::test(app=crate::support::create_app)]
async fn float_value_safe_scale_and_unbounded(_app: laravel::Application) {
    check(
        &resolved_formatter().await,
        &[
            "unbounded_1100_digits",
            "positive_exp1001",
            "scale1001",
            "zero_scale1001",
            "zero_huge_input_scale_safe",
            "max_output_scale_zero_type",
            "max_output_scale_one_type",
            "max_output_scale_decimal_error_first",
            "max_output_scale_rational_error_first",
            "max_output_scale_malformed_first",
            "zero_max_positive_exponent",
            "max_exponent_invalid",
            "negative_max_scale_invalid",
            "exponent_out_of_range",
        ],
        14,
    );
}

#[laravel::test(app=crate::support::create_app)]
async fn float_value_grammar_nonfinite_errors(_app: laravel::Application) {
    check(
        &resolved_formatter().await,
        &[
            "invalid_empty",
            "invalid_dot",
            "invalid_leading_space",
            "invalid_trailing_newline",
            "invalid_underscore",
            "invalid_unicode40_cut",
            "float_nan",
            "float_inf",
            "float_minus_inf",
            "rational_zero_denominator",
            "invalid_denominator_sign",
            "invalid_decimal_numerator",
        ],
        12,
    );
}

#[laravel::test(app=crate::support::create_app)]
async fn float_value_isolated_decimal_nonintegral(_app: laravel::Application) {
    check(&resolved_formatter().await, &["decimal_fraction_error"], 1);
}

#[laravel::test(app=crate::support::create_app)]
async fn float_value_isolated_terminating_rational_nonintegral(_app: laravel::Application) {
    check(
        &resolved_formatter().await,
        &["rational_terminating_nonintegral"],
        1,
    );
}

#[laravel::test(app=crate::support::create_app)]
async fn float_value_isolated_nonterminating_rational_nonintegral(_app: laravel::Application) {
    check(&resolved_formatter().await, &["rational_nonterminating"], 1);
}

#[laravel::test(app=crate::support::create_app)]
async fn float_value_isolated_zero_denominator(_app: laravel::Application) {
    check(
        &resolved_formatter().await,
        &["rational_zero_denominator"],
        1,
    );
}

#[laravel::test(app=crate::support::create_app)]
async fn float_value_isolated_final_native_type(_app: laravel::Application) {
    check(
        &resolved_formatter().await,
        &["max_output_scale_zero_type"],
        1,
    );
}

#[laravel::test(app=crate::support::create_app)]
async fn float_value_isolated_base_before_maxscale(_app: laravel::Application) {
    check(
        &resolved_formatter().await,
        &["max_output_scale_malformed_first"],
        1,
    );
}

#[laravel::test(app=crate::support::numeric_hosts::create_scale_two_app)]
async fn float_value_independent_of_math_scale_config(_app: laravel::Application) {
    let formatter = resolved_formatter().await;
    assert_eq!(formatter.float_value("12345", 3).unwrap(), "12.345");
    assert_eq!(formatter.float_value("123.0000", 2).unwrap(), "1.23");
}
