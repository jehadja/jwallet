//! Typed metadata encoding and explicit graph recursion diagnostics.
use crate::Error;

/// Decode ordinary host metadata without interpreting application keys as commands.
pub fn decode_metadata(input: &str) -> Result<crate::Metadata, Error> {
    serde_json::from_str::<LiteralMetadata>(input)
        .map(|metadata| metadata.0)
        .map_err(|error| Error::infrastructure(error.into()))
}

/// The framework enables serde's private raw-value transport. Host metadata keys
/// are ordinary data, so use an explicit visitor at JSON and SQL read boundaries.
pub(crate) struct LiteralMetadata(pub(crate) crate::Metadata);
impl<'de> serde::Deserialize<'de> for LiteralMetadata {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct MetadataVisitor;
        impl<'de> serde::de::Visitor<'de> for MetadataVisitor {
            type Value = LiteralMetadata;
            fn expecting(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                formatter.write_str("a JSON metadata value")
            }
            fn visit_unit<E: serde::de::Error>(self) -> Result<Self::Value, E> {
                Ok(LiteralMetadata(serde_json::Value::Null))
            }
            fn visit_bool<E: serde::de::Error>(self, value: bool) -> Result<Self::Value, E> {
                Ok(LiteralMetadata(value.into()))
            }
            fn visit_i64<E: serde::de::Error>(self, value: i64) -> Result<Self::Value, E> {
                Ok(LiteralMetadata(value.into()))
            }
            fn visit_u64<E: serde::de::Error>(self, value: u64) -> Result<Self::Value, E> {
                Ok(LiteralMetadata(value.into()))
            }
            fn visit_f64<E: serde::de::Error>(self, value: f64) -> Result<Self::Value, E> {
                serde_json::Number::from_f64(value)
                    .map(|number| LiteralMetadata(serde_json::Value::Number(number)))
                    .ok_or_else(|| E::custom("Metadata contains a non-finite number"))
            }
            fn visit_str<E: serde::de::Error>(self, value: &str) -> Result<Self::Value, E> {
                Ok(LiteralMetadata(value.into()))
            }
            fn visit_string<E: serde::de::Error>(self, value: String) -> Result<Self::Value, E> {
                Ok(LiteralMetadata(value.into()))
            }
            fn visit_seq<A: serde::de::SeqAccess<'de>>(
                self,
                mut sequence: A,
            ) -> Result<Self::Value, A::Error> {
                let mut values = Vec::new();
                while let Some(LiteralMetadata(value)) = sequence.next_element()? {
                    values.push(value);
                }
                Ok(LiteralMetadata(serde_json::Value::Array(values)))
            }
            fn visit_map<A: serde::de::MapAccess<'de>>(
                self,
                mut map: A,
            ) -> Result<Self::Value, A::Error> {
                let mut values = serde_json::Map::new();
                while let Some((key, LiteralMetadata(value))) =
                    map.next_entry::<String, LiteralMetadata>()?
                {
                    values.insert(key, value);
                }
                Ok(LiteralMetadata(serde_json::Value::Object(values)))
            }
        }
        deserializer.deserialize_any(MetadataVisitor)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum JsonNode {
    Null,
    Value(crate::Metadata),
    Integer(i64),
    Array(Vec<usize>),
}
#[derive(Clone, Debug, PartialEq)]
pub struct JsonGraph {
    pub root: usize,
    pub nodes: Vec<JsonNode>,
}

impl JsonGraph {
    /// Carry ordinary typed metadata without converting its strings or numeric tags.
    pub fn from_metadata(value: crate::Metadata) -> Self {
        Self {
            root: 0,
            nodes: vec![JsonNode::Value(value)],
        }
    }
}

/// Replaceable source JsonServiceInterface; custom results and errors pass through.
pub trait JsonOperations: Send + Sync {
    fn encode(&self, graph: &JsonGraph) -> Result<Option<String>, Error>;
}

#[derive(Default)]
pub struct JsonService;
impl JsonService {
    pub fn new() -> Self {
        Self
    }
    /// Encode typed metadata or an explicit graph.
    ///
    /// Null input and source recursion/depth errors return `None`. A malformed
    /// graph is a transport failure, distinct from a PHP encoder failure.
    pub fn encode(&self, graph: &JsonGraph) -> Result<Option<String>, Error> {
        let root = graph.nodes.get(graph.root).ok_or_else(invalid_graph)?;
        if matches!(root, JsonNode::Integer(_))
            || matches!(root, JsonNode::Value(value) if !(value.is_null() || value.is_array() || value.is_object()))
            || graph.nodes.iter().any(|node| match node {
                JsonNode::Array(children) => {
                    children.iter().any(|child| *child >= graph.nodes.len())
                }
                _ => false,
            })
        {
            return Err(invalid_graph());
        }
        if matches!(
            root,
            JsonNode::Null | JsonNode::Value(serde_json::Value::Null)
        ) {
            return Ok(None);
        }
        let mut output = String::new();
        let mut ancestors = Vec::new();
        if append_node(graph, graph.root, &mut ancestors, &mut output) {
            Ok(Some(output))
        } else {
            Ok(None)
        }
    }
}

impl JsonOperations for JsonService {
    fn encode(&self, graph: &JsonGraph) -> Result<Option<String>, Error> {
        JsonService::encode(self, graph)
    }
}

fn invalid_graph() -> Error {
    Error::from_parts(
        crate::ErrorKind::External,
        "JSON graph must have a null/array root and valid node references",
        "invalid_json_graph",
        crate::ErrorOrigin::Infrastructure,
        None,
    )
}

fn append_node(
    graph: &JsonGraph,
    index: usize,
    ancestors: &mut Vec<usize>,
    output: &mut String,
) -> bool {
    // encode validates every node reference before any source-like serialization.
    match &graph.nodes[index] {
        JsonNode::Null => output.push_str("null"),
        JsonNode::Value(value) => return append_metadata(value, ancestors.len(), output),
        JsonNode::Integer(value) => output.push_str(&value.to_string()),
        JsonNode::Array(children) => {
            // PHP json_encode's default depth counts arrays, not scalar leaves.
            if ancestors.len() >= 512 || ancestors.contains(&index) {
                return false;
            }
            ancestors.push(index);
            output.push('[');
            for (position, child) in children.iter().enumerate() {
                if position != 0 {
                    output.push(',');
                }
                if !append_node(graph, *child, ancestors, output) {
                    ancestors.pop();
                    return false;
                }
            }
            output.push(']');
            ancestors.pop();
        }
    }
    true
}

fn append_metadata(value: &crate::Metadata, depth: usize, output: &mut String) -> bool {
    use serde_json::Value;
    match value {
        Value::Null => output.push_str("null"),
        Value::Bool(value) => output.push_str(if *value { "true" } else { "false" }),
        Value::String(value) => append_string(value, output),
        Value::Number(value) => return append_number(value, output),
        Value::Array(values) => {
            if depth >= 512 {
                return false;
            }
            output.push('[');
            for (index, value) in values.iter().enumerate() {
                if index != 0 {
                    output.push(',');
                }
                if !append_metadata(value, depth + 1, output) {
                    return false;
                }
            }
            output.push(']');
        }
        Value::Object(values) => {
            if depth >= 512 {
                return false;
            }
            output.push('{');
            for (index, (key, value)) in values.iter().enumerate() {
                if index != 0 {
                    output.push(',');
                }
                append_string(key, output);
                output.push(':');
                if !append_metadata(value, depth + 1, output) {
                    return false;
                }
            }
            output.push('}');
        }
    }
    true
}

fn append_string(value: &str, output: &mut String) {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    output.push('"');
    for character in value.chars() {
        match character {
            '"' => output.push_str("\\\""),
            '\\' => output.push_str("\\\\"),
            '/' => output.push_str("\\/"),
            '\u{8}' => output.push_str("\\b"),
            '\u{c}' => output.push_str("\\f"),
            '\n' => output.push_str("\\n"),
            '\r' => output.push_str("\\r"),
            '\t' => output.push_str("\\t"),
            '\u{20}'..='\u{7f}' => output.push(character),
            _ => {
                let mut encoded = [0; 2];
                for &unit in character.encode_utf16(&mut encoded).iter() {
                    output.push_str("\\u");
                    for shift in [12, 8, 4, 0] {
                        output.push(HEX[usize::from((unit >> shift) & 15)] as char);
                    }
                }
            }
        }
    }
    output.push('"');
}

// Only finite JSON float tokens reach this formatting boundary. Exact wallet
// amounts are strings and never enter this path.
fn append_number(value: &serde_json::Number, output: &mut String) -> bool {
    let rendered = value.to_string();
    if !value.is_f64() {
        output.push_str(&rendered);
        return true;
    }
    let (negative, token) = rendered
        .strip_prefix('-')
        .map_or((false, rendered.as_str()), |token| (true, token));
    let (mantissa, offset) = match token.split_once('e') {
        Some((mantissa, exponent)) => match exponent.parse::<i32>() {
            Ok(exponent) => (mantissa, exponent),
            Err(_) => return false,
        },
        None => (token, 0),
    };
    let Ok(point) = i32::try_from(mantissa.find('.').unwrap_or(mantissa.len())) else {
        return false;
    };
    let mut digits: Vec<u8> = mantissa.bytes().filter(|byte| *byte != b'.').collect();
    let Some(first) = digits.iter().position(|digit| *digit != b'0') else {
        output.push_str(if negative { "-0" } else { "0" });
        return true;
    };
    let Ok(first_offset) = i32::try_from(first) else {
        return false;
    };
    let exponent = point - 1 + offset - first_offset;
    digits.drain(..first);
    while digits.last() == Some(&b'0') {
        digits.pop();
    }
    if negative {
        output.push('-');
    }
    if !(-4..17).contains(&exponent) {
        output.push(digits[0] as char);
        output.push('.');
        if digits.len() == 1 {
            output.push('0');
        } else {
            output.extend(digits[1..].iter().map(|digit| *digit as char));
        }
        output.push('e');
        if exponent >= 0 {
            output.push('+');
        }
        output.push_str(&exponent.to_string());
    } else if exponent < 0 {
        output.push_str("0.");
        for _ in 0..(-exponent - 1) {
            output.push('0');
        }
        output.extend(digits.iter().map(|digit| *digit as char));
    } else {
        let Ok(point) = usize::try_from(exponent + 1) else {
            return false;
        };
        for index in 0..point.max(digits.len()) {
            if index == point {
                output.push('.');
            }
            output.push(digits.get(index).copied().unwrap_or(b'0') as char);
        }
    }
    true
}

#[cfg(test)]
mod checks {
    use super::*;

    fn cases() -> Vec<serde_json::Value> {
        let probe: serde_json::Value = serde_json::from_str(include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/docs/architecture/probes/json-graph.json"
        )))
        .unwrap();
        assert_eq!(probe["cases"].as_array().unwrap().len(), 14);
        probe["cases"].as_array().unwrap().clone()
    }

    fn graph(case: &serde_json::Value) -> JsonGraph {
        JsonGraph {
            root: case["graph"]["root"].as_u64().unwrap() as usize,
            nodes: case["graph"]["nodes"]
                .as_array()
                .unwrap()
                .iter()
                .map(|node| match node["type"].as_str().unwrap() {
                    "null" => JsonNode::Null,
                    "int" => JsonNode::Integer(node["value"].as_str().unwrap().parse().unwrap()),
                    "array" => JsonNode::Array(
                        node["children"]
                            .as_array()
                            .unwrap()
                            .iter()
                            .map(|child| child.as_u64().unwrap() as usize)
                            .collect(),
                    ),
                    other => panic!("unsupported characterized node {other}"),
                })
                .collect(),
        }
    }

    fn check(ids: &[&str]) {
        let rows = cases();
        for id in ids {
            let case = rows.iter().find(|case| case["id"] == *id).unwrap();
            let expected = match case["returned"]["type"].as_str().unwrap() {
                "null" => None,
                "string" => Some(case["returned"]["value"].as_str().unwrap().to_owned()),
                other => panic!("unsupported actual PHP result {other}"),
            };
            assert_eq!(
                JsonService::new().encode(&graph(case)).unwrap(),
                expected,
                "actual PHP {id}"
            );
        }
    }

    #[test]
    fn baseline_empty_array_is_runnable() {
        check(&["empty"]);
    }

    #[test]
    fn source_null_is_absent() {
        check(&["null"]);
    }

    #[test]
    fn source_lists_preserve_integer_and_nested_values() {
        check(&["single", "integer-extremes", "nested-null-empty"]);
    }

    #[test]
    fn source_shared_child_is_encoded_each_time() {
        check(&["shared-child"]);
    }

    #[test]
    fn source_default_depth_allows_512_arrays() {
        check(&["depth-1", "depth-2", "depth-511", "depth-512"]);
    }

    #[test]
    fn source_default_depth_rejects_513_arrays() {
        check(&["depth-513", "depth-514"]);
    }

    #[test]
    fn source_recursion_is_absorbed() {
        check(&["self-recursion", "mutual-recursion"]);
    }

    #[test]
    fn malformed_graph_is_an_infrastructure_error() {
        // These are invalid transport graphs, not PHP array inputs or encoder failures.
        for graph in [
            JsonGraph {
                root: 1,
                nodes: vec![JsonNode::Null],
            },
            JsonGraph {
                root: 0,
                nodes: vec![JsonNode::Integer(1)],
            },
            JsonGraph {
                root: 0,
                nodes: vec![JsonNode::Array(vec![42])],
            },
        ] {
            let error = JsonService::new().encode(&graph).unwrap_err();
            assert_eq!(error.origin(), crate::ErrorOrigin::Infrastructure);
            assert_eq!(error.code(), "invalid_json_graph");
        }
    }
}

#[cfg(test)]
mod binding_checks {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::{Arc, Mutex};

    fn builder() -> laravel::foundation::ApplicationBuilder {
        laravel::Application::configure()
            .for_testing(env!("CARGO_MANIFEST_DIR"))
            .with_envs([
                ("DB_CONNECTION", "sqlite"),
                ("DATABASE_URL", "sqlite::memory:"),
                ("DB_MAX_CONNECTIONS", "1"),
            ])
            .with_providers(|providers| {
                providers.add(crate::JwalletServiceProvider);
            })
    }
    fn default_app() -> laravel::Application {
        builder().create()
    }

    #[derive(Default)]
    struct MarkerJson {
        inputs: Mutex<Vec<JsonGraph>>,
    }
    impl JsonOperations for MarkerJson {
        fn encode(&self, input: &JsonGraph) -> Result<Option<String>, Error> {
            self.inputs.lock().unwrap().push(input.clone());
            Ok(Some("actual-custom-marker".to_owned()))
        }
    }
    fn marker_app() -> laravel::Application {
        builder()
            .with_services(|services| {
                services.singleton(async |_| Ok(MarkerJson::default()));
                services.singleton_as(async |app| {
                    Ok(app.resolve::<MarkerJson>().await? as Arc<dyn JsonOperations>)
                });
            })
            .create()
    }

    #[derive(Default)]
    struct ThrowingJson {
        calls: AtomicUsize,
    }
    impl JsonOperations for ThrowingJson {
        fn encode(&self, _input: &JsonGraph) -> Result<Option<String>, Error> {
            self.calls.fetch_add(1, Ordering::SeqCst);
            Err(Error::from_parts(
                crate::ErrorKind::Runtime,
                "actual-json-override-failure",
                "77",
                crate::ErrorOrigin::External,
                None,
            ))
        }
    }
    fn throwing_app() -> laravel::Application {
        builder()
            .with_services(|services| {
                services.singleton(async |_| Ok(ThrowingJson::default()));
                services.singleton_as(async |app| {
                    Ok(app.resolve::<ThrowingJson>().await? as Arc<dyn JsonOperations>)
                });
            })
            .create()
    }

    fn one() -> JsonGraph {
        JsonGraph {
            root: 0,
            nodes: vec![JsonNode::Array(vec![1]), JsonNode::Integer(1)],
        }
    }

    #[laravel::test(app=crate::json::binding_checks::default_app)]
    async fn default_interface_baseline_is_runnable(_app: laravel::Application) {
        let encoder = laravel::resolve::<dyn JsonOperations>().await.unwrap();
        assert_eq!(encoder.encode(&one()).unwrap(), Some("[1]".to_owned()));
    }

    #[laravel::test(app=crate::json::binding_checks::default_app)]
    async fn source_concrete_resolutions_are_distinct(_app: laravel::Application) {
        let a = laravel::resolve::<JsonService>().await.unwrap();
        let b = laravel::resolve::<JsonService>().await.unwrap();
        assert!(!std::ptr::addr_eq(&*a, &*b));
    }

    #[laravel::test(app=crate::json::binding_checks::default_app)]
    async fn source_interface_is_shared_and_has_its_own_concrete(_app: laravel::Application) {
        let concrete = laravel::resolve::<JsonService>().await.unwrap();
        let a = laravel::resolve::<dyn JsonOperations>().await.unwrap();
        let b = laravel::resolve::<dyn JsonOperations>().await.unwrap();
        assert!(std::ptr::addr_eq(&*a, &*b));
        assert!(!std::ptr::addr_eq(&*concrete, &*a));
    }

    #[laravel::test(app=crate::json::binding_checks::marker_app)]
    async fn actual_override_receives_null_and_array_without_default_policy(
        _app: laravel::Application,
    ) {
        let encoder = laravel::resolve::<dyn JsonOperations>().await.unwrap();
        let null = JsonGraph {
            root: 0,
            nodes: vec![JsonNode::Null],
        };
        let array = one();
        assert_eq!(
            encoder.encode(&null).unwrap(),
            Some("actual-custom-marker".to_owned())
        );
        assert_eq!(
            encoder.encode(&array).unwrap(),
            Some("actual-custom-marker".to_owned())
        );
        let marker = laravel::resolve::<MarkerJson>().await.unwrap();
        assert_eq!(*marker.inputs.lock().unwrap(), vec![null, array]);
        let default = laravel::resolve::<JsonService>().await.unwrap();
        assert_eq!(default.encode(&one()).unwrap(), Some("[1]".to_owned()));
    }

    #[laravel::test(app=crate::json::binding_checks::throwing_app)]
    async fn actual_override_error_is_not_absorbed(_app: laravel::Application) {
        let encoder = laravel::resolve::<dyn JsonOperations>().await.unwrap();
        let null = JsonGraph {
            root: 0,
            nodes: vec![JsonNode::Null],
        };
        let actual = encoder.encode(&null).unwrap_err();
        assert_eq!(actual.kind(), crate::ErrorKind::Runtime);
        assert_eq!(actual.origin(), crate::ErrorOrigin::External);
        assert_eq!(actual.message(), "actual-json-override-failure");
        assert_eq!(actual.code(), "77");
        assert!(actual.previous().is_none());
        let throwing = laravel::resolve::<ThrowingJson>().await.unwrap();
        assert_eq!(throwing.calls.load(Ordering::SeqCst), 1);
    }
}
