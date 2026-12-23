//! PHP decoded-array assertion and input-merge boundaries; no wallet behavior.

use serde_json::{Map, Value};

#[derive(Clone, Debug, Eq, PartialEq)]
enum PhpKey {
    Integer(i64),
    Text(String),
}

fn key_from_json(key: &str) -> PhpKey {
    if let Ok(integer) = key.parse::<i64>()
        && integer.to_string() == key
    {
        return PhpKey::Integer(integer);
    }
    PhpKey::Text(key.to_owned())
}

fn array_entries(value: &Value) -> Option<Vec<(PhpKey, &Value)>> {
    match value {
        Value::Array(values) => Some(
            values
                .iter()
                .enumerate()
                .map(|(index, value)| {
                    (
                        PhpKey::Integer(i64::try_from(index).expect("PHP array index fits i64")),
                        value,
                    )
                })
                .collect(),
        ),
        Value::Object(values) => Some(
            values
                .iter()
                .map(|(key, value)| (key_from_json(key), value))
                .collect(),
        ),
        _ => None,
    }
}

/// Match PHP `===` for JSON-decoded associative metadata arrays and scalars.
pub fn php_array_same(expected: &Value, actual: &Value) -> bool {
    match (array_entries(expected), array_entries(actual)) {
        (Some(expected), Some(actual)) => {
            expected.len() == actual.len()
                && expected
                    .iter()
                    .zip(actual.iter())
                    .all(|((ek, ev), (ak, av))| ek == ak && php_array_same(ev, av))
        }
        (Some(_), None) | (None, Some(_)) => false,
        (None, None) => match (expected, actual) {
            (Value::Null, Value::Null) => true,
            (Value::Bool(expected), Value::Bool(actual)) => expected == actual,
            (Value::String(expected), Value::String(actual)) => expected == actual,
            (Value::Number(expected), Value::Number(actual)) => {
                if let (Some(expected), Some(actual)) = (expected.as_i64(), actual.as_i64()) {
                    expected == actual
                } else if expected.is_f64() && actual.is_f64() {
                    expected.as_f64() == actual.as_f64()
                } else if (expected.is_i64() && actual.is_f64())
                    || (expected.is_f64() && actual.is_i64())
                {
                    false
                } else {
                    panic!(
                        "metadata scalar is outside the supported native PHP integer/float boundary"
                    )
                }
            }
            _ => false,
        },
    }
}

/// Reproduce the source's pure `array_merge($meta ?? [], $patch)` input expression.
pub fn php_array_merge(first: Option<Value>, second: Value) -> Value {
    let first = first
        .filter(|value| !value.is_null())
        .unwrap_or_else(|| Value::Array(vec![]));
    let mut merged: Vec<(PhpKey, Value)> = vec![];
    let mut numeric_key = 0_i64;
    for input in [&first, &second] {
        for (key, value) in array_entries(input).expect("PHP array_merge input must be an array") {
            match key {
                PhpKey::Integer(_) => {
                    merged.push((PhpKey::Integer(numeric_key), value.clone()));
                    numeric_key = numeric_key
                        .checked_add(1)
                        .expect("PHP numeric array key fits i64");
                }
                PhpKey::Text(_) => {
                    if let Some((_, existing)) =
                        merged.iter_mut().find(|(existing, _)| *existing == key)
                    {
                        *existing = value.clone();
                    } else {
                        merged.push((key, value.clone()));
                    }
                }
            }
        }
    }
    if merged.iter().enumerate().all(|(index, (key, _))| {
        *key == PhpKey::Integer(i64::try_from(index).expect("PHP array index fits i64"))
    }) {
        Value::Array(merged.into_iter().map(|(_, value)| value).collect())
    } else {
        let mut result = Map::new();
        for (key, value) in merged {
            let key = match key {
                PhpKey::Integer(value) => value.to_string(),
                PhpKey::Text(value) => value,
            };
            result.insert(key, value);
        }
        Value::Object(result)
    }
}

#[cfg(test)]
mod array_checks {
    use super::*;
    use serde_json::json;

    #[test]
    fn strict_arrays_preserve_key_order_and_scalar_value_types() {
        assert!(php_array_same(
            &json!({"a":1,"b":"2"}),
            &json!({"a":1,"b":"2"})
        ));
        assert!(!php_array_same(
            &json!({"a":1,"b":"2"}),
            &json!({"b":"2","a":1})
        ));
        assert!(!php_array_same(&json!([1]), &json!([1.0])));
        assert!(!php_array_same(&json!([true]), &json!([1])));
    }

    #[test]
    fn decoded_php_array_keys_and_empty_containers_follow_native_php() {
        assert!(php_array_same(&json!({}), &json!([])));
        assert!(php_array_same(
            &json!({"0":"a","1":"b"}),
            &json!(["a", "b"])
        ));
        assert!(!php_array_same(&json!({"00":"a"}), &json!(["a"])));
        assert!(!php_array_same(&Value::Null, &json!([])));
    }

    #[test]
    fn recursive_metadata_equality_keeps_php_float_matcher_policy() {
        assert!(php_array_same(
            &json!({"x":[null,{"v":-0.0}]}),
            &json!({"x":[null,{"v":0.0}]})
        ));
        assert!(!php_array_same(
            &json!({"x":[null,{"v":0}]}),
            &json!({"x":[null,{"v":0.0}]})
        ));
    }

    #[test]
    fn merge_reindexes_numeric_keys_and_overwrites_string_values_in_place() {
        let merged = php_array_merge(
            Some(json!({"description":"old","2":"a","x":null})),
            json!({"description":"new","7":"b"}),
        );
        let object = merged
            .as_object()
            .expect("mixed PHP array encodes as object");
        assert_eq!(
            object.keys().map(String::as_str).collect::<Vec<_>>(),
            vec!["description", "0", "x", "1"]
        );
        assert_eq!(object["description"], "new");
        assert_eq!(object["0"], "a");
        assert_eq!(object["1"], "b");
        assert!(object["x"].is_null());
    }

    #[test]
    fn merge_coalesces_nullable_source_metadata_and_keeps_dense_arrays() {
        assert_eq!(
            php_array_merge(None, json!({"description":"approved"})),
            json!({"description":"approved"})
        );
        assert_eq!(
            php_array_merge(Some(json!(["a"])), json!(["b"])),
            json!(["a", "b"])
        );
    }
}

/// Source-only native numeric subtraction/assignment into associative metadata.
/// Checked integer and finite float inputs only; this is not package arithmetic.
pub fn php_array_subtract(meta: Option<Value>, key: &str, amount: i64) -> Value {
    assert!(
        matches!(key_from_json(key), PhpKey::Text(_)),
        "source subtraction key must be a string key"
    );
    let input = meta
        .filter(|value| !value.is_null())
        .unwrap_or_else(|| Value::Array(vec![]));
    let mut output = Map::new();
    for (entry, value) in array_entries(&input).expect("source metadata input must be an array") {
        let encoded = match entry {
            PhpKey::Integer(index) => index.to_string(),
            PhpKey::Text(text) => text,
        };
        output.insert(encoded, value.clone());
    }
    let number = match output.get(key).filter(|value| !value.is_null()) {
        None => Value::from(
            0_i64
                .checked_sub(amount)
                .expect("source integer subtraction fits native PHP int"),
        ),
        Some(Value::Number(number)) if number.is_i64() => Value::from(
            number
                .as_i64()
                .unwrap()
                .checked_sub(amount)
                .expect("source integer subtraction fits native PHP int"),
        ),
        Some(Value::Number(number)) if number.is_f64() => {
            let difference = number.as_f64().unwrap() - amount as f64;
            Value::Number(
                serde_json::Number::from_f64(difference)
                    .expect("source native float subtraction is finite"),
            )
        }
        _ => panic!("source metadata subtraction requires supported native integer/float input"),
    };
    output.insert(key.to_owned(), number);
    Value::Object(output)
}

#[cfg(test)]
mod assignment_checks {
    use super::*;
    use serde_json::json;
    #[test]
    fn source_assignment_keeps_scalar_type_existing_keys_and_order() {
        assert!(php_array_same(
            &php_array_subtract(None, "credit", 1000),
            &json!({"credit":-1000})
        ));
        assert!(php_array_same(
            &php_array_subtract(
                Some(json!({"note":"real","credit":null,"0":"zero"})),
                "credit",
                1000
            ),
            &json!({"note":"real","credit":-1000,"0":"zero"})
        ));
        assert!(php_array_same(
            &php_array_subtract(Some(json!(["first", "second"])), "credit", 1000),
            &json!({"0":"first","1":"second","credit":-1000})
        ));
        let float = php_array_subtract(Some(json!({"credit":1.5})), "credit", 1000);
        assert!(float["credit"].is_f64());
        assert_eq!(float["credit"].as_f64(), Some(-998.5));
    }
    #[test]
    fn source_assignment_rejects_unsupported_coercion_and_overflow() {
        for unsupported in [
            json!({"credit":"1"}),
            json!({"credit":true}),
            json!({"credit":[]}),
            json!({"credit":i64::MIN}),
            json!(false),
        ] {
            assert!(
                std::panic::catch_unwind(|| php_array_subtract(Some(unsupported), "credit", 1000))
                    .is_err()
            );
        }
    }
}
