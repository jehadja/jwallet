//! Auxiliary Formatter.intValue contracts from retained pinned PHP outcomes.
//! Expected raw strings/errors are only the independently retained pinned PHP observations.
use jwallet::{ErrorKind, ErrorOrigin, NumberInput, formatter::Formatter};
const OBSERVATIONS: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/docs/development/php-formatter-int-value-boundaries.json"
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
        assert_eq!(case["method"], "intValue");
        assert_eq!(case["inputs"].as_array().unwrap().len(), 1);
        let actual = formatter.int_value(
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
async fn int_value_baseline_readiness(_app: laravel::Application) {
    let formatter = resolved_formatter().await;
    let returned: String = formatter.int_value(0, 0).unwrap();
    assert_eq!(returned, "0");
}

#[laravel::test(app=crate::support::create_app)]
async fn int_value_original_two(_app: laravel::Application) {
    check(
        &resolved_formatter().await,
        &["primary_dp3", "primary_dp2"],
        2,
    );
}

#[laravel::test(app=crate::support::create_app)]
async fn int_value_down_sign_and_padding(_app: laravel::Application) {
    check(
        &resolved_formatter().await,
        &[
            "zero",
            "integer_positive",
            "integer_negative",
            "native_min",
            "native_max",
            "positive_half_down",
            "negative_half_down",
            "positive_below_minor_unit",
            "negative_below_minor_unit",
            "positive_above_minor_unit",
            "negative_above_minor_unit",
            "trailing_zero_text",
            "leading_zero_text",
            "signed_zero",
            "positive_precision0",
            "negative_precision0",
        ],
        16,
    );
}

#[laravel::test(app=crate::support::create_app)]
async fn int_value_negative_places_clamp(_app: laravel::Application) {
    check(
        &resolved_formatter().await,
        &[
            "negative_places_positive",
            "negative_places_negative",
            "min_places",
            "negative_places_malformed",
        ],
        4,
    );
}

#[laravel::test(app=crate::support::create_app)]
async fn int_value_exact_unbounded_and_safe_scales(_app: laravel::Application) {
    check(
        &resolved_formatter().await,
        &[
            "unbounded_1100_digits",
            "unbounded_1100_fraction_down",
            "positive_exp1001",
            "tiny_exp1001",
            "scale1001",
            "zero_scale1001",
            "zero_huge_input_scale_safe",
            "zero_max_positive_exponent",
            "max_exponent_invalid",
            "negative_max_scale_invalid",
            "exponent_out_of_range",
        ],
        11,
    );
}

#[laravel::test(app=crate::support::create_app)]
async fn int_value_legacy_float_p14(_app: laravel::Application) {
    check(
        &resolved_formatter().await,
        &[
            "float_1_005_down",
            "float_negative_1_005_down",
            "float_binary_expression",
            "float_long",
            "float_near_integer_p14",
            "float_negative_zero",
            "float_scientific_small",
            "float_subnormal",
            "float_subnormal_shift339",
            "float_max",
        ],
        10,
    );
}

#[laravel::test(app=crate::support::create_app)]
async fn int_value_rational_decimal_parse(_app: laravel::Application) {
    check(
        &resolved_formatter().await,
        &[
            "rational_terminating",
            "rational_negative",
            "rational_integral",
            "rational_zero",
            "rational_nonterminating",
        ],
        5,
    );
}

#[laravel::test(app=crate::support::create_app)]
async fn int_value_grammar_nonfinite_errors(_app: laravel::Application) {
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
async fn int_value_zero_places_unit_and_exponent_grammar(_app: laravel::Application) {
    check(
        &resolved_formatter().await,
        &[
            "zero_places0",
            "places0_decimal",
            "places1_decimal",
            "scientific_integral",
            "scientific_fraction",
            "decimal_leading_dot",
            "decimal_trailing_dot",
        ],
        7,
    );
}

#[laravel::test(app=crate::support::create_app)]
async fn int_value_isolated_malformed(_app: laravel::Application) {
    check(&resolved_formatter().await, &["invalid_dot"], 1);
}

#[laravel::test(app=crate::support::create_app)]
async fn int_value_isolated_rational_nonterminating(_app: laravel::Application) {
    check(&resolved_formatter().await, &["rational_nonterminating"], 1);
}

#[laravel::test(app=crate::support::create_app)]
async fn int_value_isolated_nonfinite(_app: laravel::Application) {
    check(&resolved_formatter().await, &["float_nan"], 1);
}

#[laravel::test(app=crate::support::create_app)]
async fn int_value_isolated_exponent_range(_app: laravel::Application) {
    check(&resolved_formatter().await, &["exponent_out_of_range"], 1);
}

#[laravel::test(app=crate::support::numeric_hosts::create_scale_two_app)]
async fn int_value_independent_of_math_scale_config(_app: laravel::Application) {
    let formatter = resolved_formatter().await;
    assert_eq!(formatter.int_value("123.45", 2).unwrap(), "12345");
    assert_eq!(formatter.int_value("1.9", -1).unwrap(), "1");
}
