//! Auxiliary comparison contracts from actual pinned PHP outcomes; never primary cases.
use jwallet::{ErrorKind, ErrorOrigin, NumberInput, math::Math};

const OBSERVATIONS: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/docs/development/php-compare-boundaries.json"
));

fn input(value: &serde_json::Value) -> NumberInput {
    match value["type"].as_str().unwrap() {
        "int" => NumberInput::Integer(value["value"].as_str().unwrap().parse().unwrap()),
        "string" => NumberInput::Text(value["value"].as_str().unwrap().to_owned()),
        "float64_bits" => NumberInput::LegacyFloat(f64::from_bits(
            u64::from_str_radix(value["value"].as_str().unwrap(), 16).unwrap(),
        )),
        unknown => panic!("unmapped actual PHP comparison input type {unknown}"),
    }
}

async fn resolved_math() -> Math {
    Math::from(
        laravel::resolve::<dyn jwallet::math::MathOperations>()
            .await
            .unwrap(),
    )
}

fn check(math: &Math, selected_ids: &[&str], constructor_scale: i64) {
    assert!(!selected_ids.is_empty());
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
        assert_eq!(case["method"], "compare");
        assert_eq!(case["constructor_scale"].as_i64(), Some(constructor_scale));
        assert_eq!(case["inputs"].as_array().unwrap().len(), 2);
        let actual = math.compare(input(&case["inputs"][0]), input(&case["inputs"][1]));
        if let Some(thrown) = case.get("thrown") {
            let error = actual.expect_err("actual PHP comparison fails while parsing its operands");
            let expected_kind = match thrown["class"].as_str().unwrap() {
                "Brick\\Math\\Exception\\NumberFormatException" => ErrorKind::NumberFormat,
                "Brick\\Math\\Exception\\RoundingNecessaryException" => {
                    ErrorKind::RoundingNecessary
                }
                unknown => panic!("unmapped actual PHP comparison error class {unknown}"),
            };
            assert_eq!(error.kind(), expected_kind, "source case {id}");
            assert_eq!(error.origin(), ErrorOrigin::External);
            assert_eq!(error.code(), thrown["code"]["value"].as_str().unwrap());
            assert_eq!(
                error.message(),
                thrown["message"].as_str().unwrap(),
                "source case {id}"
            );
            assert!(error.previous().is_none());
        } else {
            assert_eq!(case["returned"]["type"], "int");
            let expected: i64 = case["returned"]["value"].as_str().unwrap().parse().unwrap();
            assert_eq!(
                actual.unwrap(),
                expected,
                "actual PHP comparison return for {id}"
            );
        }
    }
    assert_eq!(visited, selected);
}

#[laravel::test(app=crate::support::create_app)]
async fn compare_baseline_readiness(_app: laravel::Application) {
    assert_eq!(resolved_math().await.compare(0, 0).unwrap(), 0_i64);
}

#[laravel::test(app=crate::support::create_app)]
async fn compare_native_and_sign_order(_app: laravel::Application) {
    check(
        &resolved_math().await,
        &[
            "negative_order",
            "negative_reverse_order",
            "negative_vs_positive",
            "native_min_vs_max",
            "native_max_vs_min",
            "native_text_beyond_max",
            "native_text_beyond_min",
        ],
        64,
    );
}

#[laravel::test(app=crate::support::create_app)]
async fn compare_exact_scales_and_rationals(_app: laravel::Application) {
    check(
        &resolved_math().await,
        &[
            "equal_scaled_zero",
            "rational_equals_scaled_decimal",
            "negative_rational_equals_scaled_decimal",
            "rational_less_than_decimal",
            "positive_scale_beyond_default",
            "negative_scale_beyond_default",
            "different_scales_equal",
            "huge_zero_scales_no_padding",
        ],
        64,
    );
}

#[laravel::test(app=crate::support::create_app)]
async fn compare_float_precision_and_zero(_app: laravel::Application) {
    check(
        &resolved_math().await,
        &[
            "float_precision14_vs_exact_text",
            "exact_text_vs_float_precision14",
            "float_point_one_vs_tiny_text_increment",
            "negative_float_point_one_vs_tiny_text_increment",
            "float_tie_even_vs_next_integer",
            "float_tie_even_equal_integer",
            "float_scientific_scale_numeric_equality",
            "float_smallest_subnormal_decimal_equality",
            "signed_float_zero",
        ],
        64,
    );
}

#[laravel::test(app=crate::support::create_app)]
async fn compare_unbounded_values(_app: laravel::Application) {
    check(
        &resolved_math().await,
        &[
            "unbounded_coefficient_last_digit",
            "unbounded_positive_exponents",
            "unbounded_negative_exponents",
            "negative_unbounded_positive_exponents",
        ],
        64,
    );
}

#[laravel::test(app=crate::support::create_app)]
async fn compare_constructor_scale_zero(_app: laravel::Application) {
    let actual = std::sync::Arc::new(jwallet::math::MathService::new(0));
    let math = Math::from(actual as std::sync::Arc<dyn jwallet::math::MathOperations>);
    check(&math, &["scale_zero_constructor_does_not_round"], 0);
}

#[laravel::test(app=crate::support::create_app)]
async fn compare_operand_errors(_app: laravel::Application) {
    check(
        &resolved_math().await,
        &[
            "first_zero_still_parses_second",
            "first_rational_error_precedes_second_format_error",
            "first_format_error_precedes_second_rational_error",
            "second_zero_denominator_is_parse_error",
            "first_infinity_error_precedes_second_format_error",
            "first_format_error_precedes_second_infinity",
            "negative_infinity_is_number_format",
            "nan_is_number_format",
            "huge_zero_invalid_expanded_size",
            "huge_zero_invalid_exponent_range",
        ],
        64,
    );
}

#[laravel::test(app=crate::support::create_app)]
async fn compare_first_rational_error_precedes_second_format(_app: laravel::Application) {
    check(
        &resolved_math().await,
        &["first_rational_error_precedes_second_format_error"],
        64,
    );
}

#[laravel::test(app=crate::support::create_app)]
async fn compare_first_format_error_precedes_second_rational(_app: laravel::Application) {
    check(
        &resolved_math().await,
        &["first_format_error_precedes_second_rational_error"],
        64,
    );
}

#[laravel::test(app=crate::support::create_app)]
async fn compare_first_format_error_precedes_second_infinity(_app: laravel::Application) {
    check(
        &resolved_math().await,
        &["first_format_error_precedes_second_infinity"],
        64,
    );
}
