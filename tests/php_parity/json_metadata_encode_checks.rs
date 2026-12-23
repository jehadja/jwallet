//! Real reference outputs for metadata JSON; amounts remain exact strings.
use jwallet::json::{JsonGraph, JsonService};
use serde_json::{Value, json};
fn check(id: &str, input: Value) {
    let reference: Value = serde_json::from_str(include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/docs/development/wallet-extension-contracts/json-rich-reference/stdout.json"
    )))
    .unwrap();
    let row = reference["cases"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["id"] == id)
        .unwrap();
    let expected = row["output"].as_str().map(str::to_owned);
    assert_eq!(
        JsonService::new()
            .encode(&JsonGraph::from_metadata(input))
            .unwrap(),
        expected
    );
}
#[test]
fn nested_metadata_values_and_exact_amount_strings_match_reference_json() {
    check(
        "mixed",
        json!({"label":"quote\" slash/ back\\", "nested":[true,false,null,42], "money":"123456789012345678901234567890"}),
    );
}
#[test]
fn unicode_slashes_and_controls_follow_characterized_encoding() {
    check("unicode", json!({"value":"ü😀\n\t\u{7f}"}));
}
#[test]
fn finite_json_float_formatting_is_separate_from_money() {
    check(
        "floats",
        json!([
            1.0,
            -0.0,
            0.0001,
            0.00001,
            0.000001,
            0.0000001,
            1e15,
            1e16,
            1e17,
            1e18,
            1e20,
            1e21,
            1.2345678901234567
        ]),
    );
}
#[test]
fn nonsequential_numeric_object_keys_keep_their_literal_structure() {
    check("keys", json!({"0":"zero", "2":"two", "01":"lead"}));
}
#[test]
fn empty_and_null_metadata_have_operational_default_paths() {
    check("empty", json!([]));
    check("null", Value::Null);
}
#[test]
fn rich_metadata_over_the_source_depth_limit_returns_none() {
    let reference: Value = serde_json::from_str(include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/docs/development/wallet-extension-contracts/json-rich-reference/depth-stdout.json"
    )))
    .unwrap();
    assert!(reference["output"].is_null());
    let mut input = json!({"leaf":"text"});
    for _ in 0..512 {
        input = json!([input]);
    }
    assert_eq!(
        JsonService::new()
            .encode(&JsonGraph::from_metadata(input))
            .unwrap(),
        None
    );
}

#[test]
fn finite_json_float_bit_patterns_match_independent_source_corpus() {
    let reference: Value = serde_json::from_str(include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/docs/development/wallet-extension-contracts/json-rich-reference/float-bits-stdout.json"
    )))
    .unwrap();
    for row in reference["cases"].as_array().unwrap() {
        let bits = u64::from_str_radix(row["bits"].as_str().unwrap(), 16).unwrap();
        let value = serde_json::Number::from_f64(f64::from_bits(bits)).unwrap();
        let actual = JsonService::new()
            .encode(&JsonGraph::from_metadata(Value::Array(vec![
                Value::Number(value),
            ])))
            .unwrap();
        assert_eq!(
            actual.as_deref(),
            row["output"].as_str(),
            "actual finite JSON bits {bits:016x}"
        );
    }
}
