//! Auxiliary Math.negative contracts from independently retained pinned PHP outcomes.
//! Raw expectations only from the direct pinned PHP corpus.
use jwallet::{ErrorKind, ErrorOrigin};
use jwallet::{NumberInput, math::Math};
const OBSERVATIONS: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/docs/development/php-math-negative-boundaries.json"
));
fn input(value: &serde_json::Value) -> NumberInput {
    match value["type"].as_str().unwrap() {
        "int" => NumberInput::Integer(value["value"].as_str().unwrap().parse().unwrap()),
        "string" => NumberInput::Text(value["value"].as_str().unwrap().to_owned()),
        "float64_bits" => NumberInput::LegacyFloat(f64::from_bits(
            u64::from_str_radix(value["value"].as_str().unwrap(), 16).unwrap(),
        )),
        unknown => panic!("unmapped retained PHP tag {unknown}"),
    }
}
async fn resolved_math() -> Math {
    Math::from(
        laravel::resolve::<dyn jwallet::math::MathOperations>()
            .await
            .unwrap(),
    )
}
fn check(default_math: &Math, ids: &[&str], expected_count: usize) {
    assert!(!ids.is_empty());
    assert_eq!(ids.len(), expected_count);
    let selected: std::collections::BTreeSet<_> = ids.iter().copied().collect();
    assert_eq!(selected.len(), ids.len());
    let observations: serde_json::Value = serde_json::from_str(OBSERVATIONS).unwrap();
    let mut visited = std::collections::BTreeSet::new();
    for case in observations["cases"].as_array().unwrap() {
        let id = case["id"].as_str().unwrap();
        if !selected.contains(id) {
            continue;
        }
        assert!(visited.insert(id));
        assert_eq!(case["method"], "negative");
        assert_eq!(case["inputs"].as_array().unwrap().len(), 1);
        let scale = case["constructor_scale"].as_i64().unwrap();
        // Only explicit nondefault source constructors use a direct concrete instance.
        let custom = (scale != 64).then(|| {
            Math::from(std::sync::Arc::new(jwallet::math::MathService::new(scale))
                as std::sync::Arc<dyn jwallet::math::MathOperations>)
        });
        let math = custom.as_ref().unwrap_or(default_math);
        let actual = math.negative(input(&case["inputs"][0]));
        if let Some(thrown) = case.get("thrown") {
            let error = actual.expect_err("actual pinned PHP negative throws for this input");
            let kind = match thrown["class"].as_str().unwrap() {
                "Brick\\Math\\Exception\\NumberFormatException" => ErrorKind::NumberFormat,
                "Brick\\Math\\Exception\\RoundingNecessaryException" => {
                    ErrorKind::RoundingNecessary
                }
                unknown => panic!("unmapped pinned PHP class {unknown}"),
            };
            assert_eq!(error.kind(), kind, "source {id}");
            assert_eq!(error.origin(), ErrorOrigin::External, "source {id}");
            assert_eq!(thrown["code"]["type"], "int");
            assert_eq!(
                error.code(),
                thrown["code"]["value"].as_str().unwrap(),
                "source {id}"
            );
            assert_eq!(
                error.message(),
                thrown["message"].as_str().unwrap(),
                "source {id}"
            );
            assert!(thrown["previous"].is_null());
            assert!(error.previous().is_none(), "source {id}");
        } else {
            assert_eq!(case["returned"]["type"], "string");
            assert_eq!(
                actual.unwrap(),
                case["returned"]["value"].as_str().unwrap(),
                "actual raw pinned PHP return for {id}"
            );
        }
    }
    assert_eq!(visited, selected);
}

#[laravel::test(app=crate::support::create_app)]
async fn negative_operational_readiness(_app: laravel::Application) {
    let math = resolved_math().await;
    let returned: String = math.negative(0).unwrap();
    assert_eq!(returned, "0");
    assert_eq!(math.compare(returned, 0).unwrap(), 0_i64);
}

#[laravel::test(app=crate::support::create_app)]
async fn negative_native_and_signed_exact(_app: laravel::Application) {
    check(
        &resolved_math().await,
        &[
            "native_zero",
            "native_one",
            "native_negative_one",
            "native_max",
            "native_min",
            "positive_fraction",
            "negative_fraction",
            "positive_scaled_zero",
            "negative_scaled_zero",
            "leading_zeros",
            "leading_dot",
            "trailing_dot",
        ],
        12,
    );
}

#[laravel::test(app=crate::support::create_app)]
async fn negative_exact_unbounded_and_scientific(_app: laravel::Application) {
    check(
        &resolved_math().await,
        &[
            "unbounded_1100_digits",
            "unbounded_negative_1100_digits",
            "native_min_beyond",
            "positive_exponent1001",
            "negative_exponent1001",
            "negative_value_tiny",
            "bounded_zero_scale1001",
            "scientific_trailing_zero",
            "zero_max_positive_exponent_safe",
        ],
        9,
    );
}

#[laravel::test(app=crate::support::create_app)]
async fn negative_legacy_float_p14(_app: laravel::Application) {
    check(
        &resolved_math().await,
        &[
            "float_long",
            "float_near_integer_p14",
            "float_binary_expression",
            "float_scientific_scale8",
            "float_negative_scientific_scale8",
            "float_subnormal",
            "float_negative_subnormal",
            "float_max",
            "float_negative_zero",
            "float_positive_zero",
        ],
        10,
    );
}

#[laravel::test(app=crate::support::create_app)]
async fn negative_rational_decimal_conversion(_app: laravel::Application) {
    check(
        &resolved_math().await,
        &[
            "rational_terminating",
            "rational_negative",
            "rational_integral",
            "rational_zero",
            "rational_decimal_minimal_scale",
            "rational_nonterminating",
            "rational_zero_denominator",
        ],
        7,
    );
}

#[laravel::test(app=crate::support::create_app)]
async fn negative_constructor_scale_ignored(_app: laravel::Application) {
    check(
        &resolved_math().await,
        &[
            "constructor2_scaled_zero",
            "constructor2",
            "constructor0",
            "constructor_negative",
            "constructor_max",
        ],
        5,
    );
}

#[laravel::test(app=crate::support::create_app)]
async fn negative_format_and_nonfinite_errors(_app: laravel::Application) {
    check(
        &resolved_math().await,
        &[
            "invalid_empty",
            "invalid_dot",
            "invalid_space",
            "invalid_newline",
            "invalid_underscore",
            "invalid_unicode40_cut",
            "invalid_denominator_sign",
            "float_nan_error",
            "float_inf_error",
            "float_minus_inf_error",
        ],
        10,
    );
}

#[laravel::test(app=crate::support::create_app)]
async fn negative_safe_parser_limits(_app: laravel::Application) {
    check(
        &resolved_math().await,
        &[
            "positive_max_exponent_invalid",
            "negative_max_scale_invalid",
            "exponent_below_min_invalid",
        ],
        3,
    );
}

#[laravel::test(app=crate::support::create_app)]
async fn negative_isolated_malformed(_app: laravel::Application) {
    check(&resolved_math().await, &["invalid_dot"], 1);
}

#[laravel::test(app=crate::support::create_app)]
async fn negative_isolated_nonterminating(_app: laravel::Application) {
    check(&resolved_math().await, &["rational_nonterminating"], 1);
}

#[laravel::test(app=crate::support::create_app)]
async fn negative_isolated_zero_denominator(_app: laravel::Application) {
    check(&resolved_math().await, &["rational_zero_denominator"], 1);
}

#[laravel::test(app=crate::support::create_app)]
async fn negative_isolated_nonfinite(_app: laravel::Application) {
    check(&resolved_math().await, &["float_nan_error"], 1);
}

#[laravel::test(app=crate::support::create_app)]
async fn negative_isolated_exponent_range(_app: laravel::Application) {
    check(&resolved_math().await, &["exponent_below_min_invalid"], 1);
}

#[laravel::test(app=crate::support::numeric_hosts::create_scale_two_app)]
async fn negative_real_configured_scale_two(_app: laravel::Application) {
    let math = resolved_math().await;
    assert_eq!(math.negative("1.2300").unwrap(), "-1.2300");
    assert_eq!(math.negative("-0.000").unwrap(), "0.000");
}
