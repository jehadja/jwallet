//! Auxiliary Math.powTen contracts from independently retained pinned PHP outcomes.
//! Raw expectations only from the direct pinned PHP corpus.
use jwallet::{NumberInput, math::Math};
const OBSERVATIONS: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/docs/development/php-math-pow-ten-boundaries.json"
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
        assert_eq!(case["method"], "powTen");
        assert_eq!(case["inputs"].as_array().unwrap().len(), 1);
        let scale = case["constructor_scale"].as_i64().unwrap();
        // Only explicit nondefault source constructors use a direct concrete instance.
        let custom = (scale != 64).then(|| {
            Math::from(std::sync::Arc::new(jwallet::math::MathService::new(scale))
                as std::sync::Arc<dyn jwallet::math::MathOperations>)
        });
        let math = custom.as_ref().unwrap_or(default_math);
        let actual = math.pow_ten(input(&case["inputs"][0]));
        assert_eq!(case["returned"]["type"], "string");
        assert_eq!(
            actual.unwrap(),
            case["returned"]["value"].as_str().unwrap(),
            "actual raw pinned PHP return for {id}"
        );
    }
    assert_eq!(visited, selected);
}

#[laravel::test(app=crate::support::create_app)]
async fn pow_ten_operational_readiness(_app: laravel::Application) {
    let math = resolved_math().await;
    let returned: String = math.pow_ten(0).unwrap();
    // Structural baseline readiness only: source powTen never returns numeric0.
    // The separate native_zero literal checks the real source result and must red.
    assert!(!returned.is_empty());
    let _: i64 = math
        .compare(returned, 0)
        .expect("actual baseline returns a parseable numeric string");
}

#[laravel::test(app=crate::support::create_app)]
async fn pow_ten_native_small_powers(_app: laravel::Application) {
    check(
        &resolved_math().await,
        &[
            "native_zero",
            "native_one",
            "native_two",
            "native_three",
            "native_ten",
            "native_32",
            "native_1001",
            "native_negative",
            "native_min_clamped",
        ],
        9,
    );
}

#[laravel::test(app=crate::support::create_app)]
async fn pow_ten_configured_and_direct_scales(_app: laravel::Application) {
    check(
        &resolved_math().await,
        &[
            "scale2_zero",
            "scale0",
            "scale2",
            "scale3",
            "scale1001",
            "negative_constructor_clamped",
            "min_constructor_clamped",
            "scale0_zero",
        ],
        8,
    );
}

#[laravel::test(app=crate::support::create_app)]
async fn pow_ten_float_native_cast_not_p14(_app: laravel::Application) {
    check(
        &resolved_math().await,
        &[
            "float_fraction_truncates",
            "float_below3_not_p14",
            "float_below1_not_p14",
            "float_negative_fraction_clamped",
            "float_negative_zero",
            "float_subnormal",
            "float_long_truncates",
            "float_nan_cast0",
            "float_inf_cast0",
            "float_minus_inf_cast0",
        ],
        10,
    );
}

#[laravel::test(app=crate::support::create_app)]
async fn pow_ten_safe_native_wraps(_app: laravel::Application) {
    check(
        &resolved_math().await,
        &[
            "float_2pow63_wraps_min",
            "float_2pow63plus2048_negative",
            "float_negative_min",
            "float_2pow64_wrap0",
            "float_max_cast0",
            "float_negative_max_cast0",
        ],
        6,
    );
}

#[laravel::test(app=crate::support::create_app)]
async fn pow_ten_string_numeric_prefix(_app: laravel::Application) {
    check(
        &resolved_math().await,
        &[
            "text_integer",
            "text_decimal_truncates",
            "text_decimal_rounds3",
            "text_scientific300",
            "text_broken_exponent_prefix3",
            "text_ascii_whitespace_prefix",
            "text_null_terminates_prefix",
            "text_rational_prefix1",
            "text_bad_denominator_still_prefix1",
            "text_leading_zeros",
            "text_negative_huge_clamps",
            "text_negative_scientific_overflow_clamps",
            "text_zero_huge_scientific_cast0",
        ],
        13,
    );
}

#[laravel::test(app=crate::support::create_app)]
async fn pow_ten_string_nonnumeric_is_cast_not_parser(_app: laravel::Application) {
    check(
        &resolved_math().await,
        &[
            "text_empty_cast0",
            "text_word_cast0",
            "text_dot_cast0",
            "text_nan_cast0",
            "text_inf_cast0",
            "text_unicode_cast0",
            "text_nbsp_is_not_trimmed",
            "text_hex_prefix0",
            "text_underscore_prefix1",
            "text_double_minus0",
        ],
        10,
    );
}

#[laravel::test(app=crate::support::create_app)]
async fn pow_ten_isolated_float_not_precision14(_app: laravel::Application) {
    check(&resolved_math().await, &["float_below1_not_p14"], 1);
}

#[laravel::test(app=crate::support::create_app)]
async fn pow_ten_isolated_unicode_not_ascii_whitespace(_app: laravel::Application) {
    check(&resolved_math().await, &["text_nbsp_is_not_trimmed"], 1);
}

#[laravel::test(app=crate::support::numeric_hosts::create_scale_two_app)]
async fn pow_ten_real_configured_scale_two(_app: laravel::Application) {
    let math = resolved_math().await;
    assert_eq!(math.pow_ten(2).unwrap(), "100.00");
    assert_eq!(math.pow_ten(0).unwrap(), "1.00");
}
