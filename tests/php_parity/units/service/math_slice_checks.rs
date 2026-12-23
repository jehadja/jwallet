//! Auxiliary slice readiness/regression checks, never original PHP primary cases.
#[laravel::test(app=crate::support::create_app)]
async fn abs_baseline_readiness(_app: laravel::Application) {
    let math = jwallet::math::Math::from(
        laravel::resolve::<dyn jwallet::math::MathOperations>()
            .await
            .unwrap(),
    );
    let actual = math.abs(0).unwrap();
    assert_eq!(actual, "0");
    assert_eq!(crate::support::php_int(&actual), 0);
}

#[laravel::test(app=crate::support::create_app)]
async fn abs_native_integer_values(_app: laravel::Application) {
    let math = jwallet::math::Math::from(
        laravel::resolve::<dyn jwallet::math::MathOperations>()
            .await
            .unwrap(),
    );
    // Independently observed from the pinned PHP service; exact strings, no i64 cast of output.
    for (input, expected) in [
        (-123_i64, "123"),
        (123, "123"),
        (-1, "1"),
        (1, "1"),
        (0, "0"),
        (i64::MAX, "9223372036854775807"),
    ] {
        assert_eq!(math.abs(input).unwrap(), expected);
    }
}

#[laravel::test(app=crate::support::create_app)]
async fn abs_native_integer_minimum(_app: laravel::Application) {
    let math = jwallet::math::Math::from(
        laravel::resolve::<dyn jwallet::math::MathOperations>()
            .await
            .unwrap(),
    );
    assert_eq!(math.abs(i64::MIN).unwrap(), "9223372036854775808");
}

async fn check_php_legacy_float_abs(source: &str, group: Option<&str>, expected_count: usize) {
    let math = jwallet::math::Math::from(
        laravel::resolve::<dyn jwallet::math::MathOperations>()
            .await
            .unwrap(),
    );
    let observations: serde_json::Value = serde_json::from_str(source).unwrap();
    let mut count = 0;
    for case in observations["cases"].as_array().unwrap() {
        if case["method"] != "abs"
            || group.is_some_and(|group| case["group"].as_str() != Some(group))
        {
            continue;
        }
        let input = &case["inputs"][0];
        if input["type"] != "float64_bits" {
            continue;
        }
        let bits = u64::from_str_radix(input["value"].as_str().unwrap(), 16).unwrap();
        let actual = math.abs(f64::from_bits(bits));
        if let Some(thrown) = case.get("thrown") {
            let error = actual.expect_err("PHP nonfinite input actually throws NumberFormat");
            assert_eq!(error.kind(), jwallet::ErrorKind::NumberFormat);
            assert_eq!(error.origin(), jwallet::ErrorOrigin::External);
            assert_eq!(error.code(), thrown["code"]["value"].as_str().unwrap());
            assert_eq!(error.message(), thrown["message"].as_str().unwrap());
            assert!(error.previous().is_none());
        } else {
            assert_eq!(
                actual.unwrap(),
                case["returned"]["value"].as_str().unwrap(),
                "actual pinned PHP abs outcome for {} / {bits:016x}",
                case["id"]
            );
        }
        count += 1;
    }
    assert_eq!(count, expected_count);
}

const FLOAT_EARLIER: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/docs/architecture/php-numeric-characterization.json"
));
const FLOAT_BOUNDARIES: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/docs/development/php-float-boundaries.json"
));

#[laravel::test(app=crate::support::create_app)]
async fn abs_legacy_float_prior_and_signed_zero(_app: laravel::Application) {
    check_php_legacy_float_abs(FLOAT_EARLIER, None, 7).await;
}
#[laravel::test(app=crate::support::create_app)]
async fn abs_legacy_float_precision14_ties(_app: laravel::Application) {
    check_php_legacy_float_abs(FLOAT_BOUNDARIES, Some("precision14_ties_and_carries"), 18).await;
}
#[laravel::test(app=crate::support::create_app)]
async fn abs_legacy_float_notation_thresholds(_app: laravel::Application) {
    check_php_legacy_float_abs(FLOAT_BOUNDARIES, Some("fixed_scientific_thresholds"), 9).await;
}
#[laravel::test(app=crate::support::create_app)]
async fn abs_legacy_float_subnormals(_app: laravel::Application) {
    check_php_legacy_float_abs(FLOAT_BOUNDARIES, Some("subnormal_normal_boundary"), 6).await;
}
#[laravel::test(app=crate::support::create_app)]
async fn abs_legacy_float_max_finite(_app: laravel::Application) {
    check_php_legacy_float_abs(FLOAT_BOUNDARIES, Some("finite_overflow_boundary"), 3).await;
}
#[laravel::test(app=crate::support::create_app)]
async fn abs_legacy_float_nonfinite_errors(_app: laravel::Application) {
    check_php_legacy_float_abs(FLOAT_BOUNDARIES, Some("nonfinite_error_taxonomy"), 5).await;
}

const TEXT_BOUNDARIES: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/docs/analysis/math-abs-text-boundaries.json"
));

fn decode_expected_hex(value: &str) -> Vec<u8> {
    let (pairs, remainder) = value.as_bytes().as_chunks::<2>();
    assert!(remainder.is_empty());
    pairs
        .iter()
        .map(|pair| u8::from_str_radix(std::str::from_utf8(pair).unwrap(), 16).unwrap())
        .collect()
}

async fn check_php_text_abs(source: &str, selected_ids: &[&str]) {
    assert!(!selected_ids.is_empty());
    assert_eq!(
        selected_ids
            .iter()
            .copied()
            .collect::<std::collections::BTreeSet<_>>()
            .len(),
        selected_ids.len()
    );
    let math = jwallet::math::Math::from(
        laravel::resolve::<dyn jwallet::math::MathOperations>()
            .await
            .unwrap(),
    );
    let observations: serde_json::Value = serde_json::from_str(source).unwrap();
    let mut visited = std::collections::BTreeSet::new();
    for case in observations["cases"].as_array().unwrap() {
        let id = case["id"].as_str().unwrap();
        if !selected_ids.contains(&id) {
            continue;
        }
        assert!(visited.insert(id));
        assert_eq!(case["method"], "abs");
        let input = if let Some(input) = case.get("input") {
            assert_eq!(input["valid_utf8"], true);
            input["utf8"]
                .as_str()
                .expect("selected source input is exactly representable UTF8")
        } else {
            assert_eq!(case["inputs"][0]["type"], "string");
            case["inputs"][0]["value"].as_str().unwrap()
        };
        let actual = math.abs(input);
        if let Some(thrown) = case.get("thrown") {
            let error = actual.expect_err("pinned PHP Text.abs actually throws");
            let expected_kind = match thrown["class"].as_str().unwrap() {
                "Brick\\Math\\Exception\\NumberFormatException" => jwallet::ErrorKind::NumberFormat,
                "Brick\\Math\\Exception\\RoundingNecessaryException" => {
                    jwallet::ErrorKind::RoundingNecessary
                }
                other => panic!("unmapped actual PHP Text.abs error class {other}"),
            };
            assert_eq!(error.kind(), expected_kind, "source case {id}");
            assert_eq!(error.origin(), jwallet::ErrorOrigin::External);
            let code = &thrown["code"]["value"];
            let expected_code = code
                .as_str()
                .map(str::to_owned)
                .unwrap_or_else(|| code.as_i64().unwrap().to_string());
            assert_eq!(error.code(), expected_code);
            assert!(error.previous().is_none());
            let expected_message = thrown
                .get("message_utf8")
                .or_else(|| thrown.get("message"))
                .unwrap()
                .as_str()
                .unwrap();
            assert_eq!(error.message(), expected_message, "source case {id}");
            if let Some(hex) = thrown.get("message_bytes_hex") {
                assert_eq!(
                    error.message().as_bytes(),
                    decode_expected_hex(hex.as_str().unwrap()),
                    "source raw error bytes for {id}"
                );
            }
        } else {
            assert_eq!(
                actual.unwrap(),
                case["returned"]["value"].as_str().unwrap(),
                "actual PHP raw Text.abs return for {id}"
            );
        }
    }
    assert_eq!(visited, selected_ids.iter().copied().collect());
}

#[laravel::test(app=crate::support::create_app)]
async fn abs_text_prior_decimals(_app: laravel::Application) {
    check_php_text_abs(
        FLOAT_EARLIER,
        &[
            "parse-0", "parse-1", "parse-2", "parse-3", "parse-4", "parse-5", "parse-6",
        ],
    )
    .await;
}
#[laravel::test(app=crate::support::create_app)]
async fn abs_text_prior_invalid_syntax(_app: laravel::Application) {
    check_php_text_abs(
        FLOAT_EARLIER,
        &[
            "parse-7",
            "parse-8",
            "parse-9",
            "parse-10",
            "parse-12",
            "parse-13",
            "parse-14",
            "parse-15",
            "grammar-edge-7",
        ],
    )
    .await;
}
#[laravel::test(app=crate::support::create_app)]
async fn abs_text_prior_rationals(_app: laravel::Application) {
    check_php_text_abs(
        FLOAT_EARLIER,
        &[
            "parse-11",
            "grammar-edge-0",
            "grammar-edge-1",
            "grammar-edge-2",
            "grammar-edge-3",
            "grammar-edge-4",
            "grammar-edge-5",
            "grammar-edge-6",
        ],
    )
    .await;
}
#[laravel::test(app=crate::support::create_app)]
async fn abs_text_unbounded_coefficient_and_exponents(_app: laravel::Application) {
    check_php_text_abs(
        FLOAT_EARLIER,
        &[
            "over-framework-digit-limit",
            "over-framework-positive-exponent-limit",
            "over-framework-negative-exponent-limit",
        ],
    )
    .await;
}
#[laravel::test(app=crate::support::create_app)]
async fn abs_text_additional_syntax(_app: laravel::Application) {
    check_php_text_abs(
        TEXT_BOUNDARIES,
        &[
            "empty",
            "plus_only",
            "minus_only",
            "missing_exponent_digits",
            "empty_integer_before_exponent",
        ],
    )
    .await;
}
#[laravel::test(app=crate::support::create_app)]
async fn abs_text_additional_scale(_app: laravel::Application) {
    check_php_text_abs(
        TEXT_BOUNDARIES,
        &[
            "scaled_positive",
            "scaled_negative_zero",
            "leading_exponent_zeros",
            "negative_exponent_zeros",
        ],
    )
    .await;
}
#[laravel::test(app=crate::support::create_app)]
async fn abs_text_additional_rationals(_app: laravel::Application) {
    check_php_text_abs(
        TEXT_BOUNDARIES,
        &[
            "rational_zero",
            "rational_reduced",
            "rational_nonterminating",
            "rational_negative_denominator",
            "rational_zero_denominator",
            "rational_denominator_leadingzeros",
        ],
    )
    .await;
}
#[laravel::test(app=crate::support::create_app)]
async fn abs_text_exponent_and_expanded_size(_app: laravel::Application) {
    check_php_text_abs(
        TEXT_BOUNDARIES,
        &[
            "zero_max_positive_exponent",
            "one_max_positive_exponent",
            "zero_max_negative_exponent",
            "zero_min_exponent",
            "zero_exponent_positive_overflow",
            "zero_exponent_negative_overflow",
            "zero_exponent_leadingzeros",
        ],
    )
    .await;
}
#[laravel::test(app=crate::support::create_app)]
async fn abs_text_exact_byte_escaping(_app: laravel::Application) {
    check_php_text_abs(
        TEXT_BOUNDARIES,
        &[
            "unicode_digit",
            "unicode_value",
            "valid_unicode_truncated_mid_sequence",
            "ascii_truncated",
            "nul",
            "quote",
            "backslash",
            "tab",
        ],
    )
    .await;
}

// Separate error checks reach each distinct outcome before any earlier success can stop a group.
#[laravel::test(app=crate::support::create_app)]
async fn abs_text_distinct_nonterminating_error(_app: laravel::Application) {
    check_php_text_abs(FLOAT_EARLIER, &["grammar-edge-0"]).await;
}
#[laravel::test(app=crate::support::create_app)]
async fn abs_text_distinct_zero_denominator_error(_app: laravel::Application) {
    check_php_text_abs(FLOAT_EARLIER, &["grammar-edge-4"]).await;
}
#[laravel::test(app=crate::support::create_app)]
async fn abs_text_distinct_exponent_range_error(_app: laravel::Application) {
    check_php_text_abs(
        TEXT_BOUNDARIES,
        &[
            "zero_min_exponent",
            "zero_exponent_positive_overflow",
            "zero_exponent_negative_overflow",
        ],
    )
    .await;
}
