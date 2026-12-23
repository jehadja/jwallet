//! Single-forward source observations. No JSON encoder, provider or identity lifetime implementation.
use jwallet::{
    Error,
    json::{JsonGraph, JsonNode, JsonService},
};
use serde_json::{Value, json};
use std::sync::{Arc, Mutex};

fn text(value: &str) -> Value {
    json!({"type":"string","value":value})
}
fn integer(value: usize) -> Value {
    json!({"type":"int","value":value.to_string()})
}
fn boolean(value: bool) -> Value {
    json!({"type":"bool","value":value})
}
fn nullable(value: &Option<String>) -> Value {
    match value {
        None => json!({"type":"null"}),
        Some(v) => text(v),
    }
}
fn raw_graph(graph: &JsonGraph) -> Value {
    json!({"root":graph.root,"nodes":graph.nodes.iter().map(|node|match node{JsonNode::Null=>json!({"kind":"null"}),JsonNode::Integer(v)=>json!({"kind":"int","value":v.to_string()}),JsonNode::Value(value)=>json!({"kind":"value","value":value}),JsonNode::Array(children)=>json!({"kind":"array","children":children})}).collect::<Vec<_>>()})
}
pub fn project_graph(graph: &JsonGraph) -> Result<Value, String> {
    if graph.nodes.len() > 4096 {
        return Err("bounded observation graph capacity exceeded".into());
    }
    if !matches!(
        graph.nodes.get(graph.root),
        Some(JsonNode::Null | JsonNode::Array(_))
    ) {
        return Err("JSON root outside source null/array carrier".into());
    }
    fn visit(
        graph: &JsonGraph,
        index: usize,
        seen: &mut std::collections::HashMap<usize, usize>,
        nodes: &mut Vec<Value>,
    ) -> Result<usize, String> {
        if let Some(found) = seen.get(&index) {
            return Ok(*found);
        }
        let actual = graph
            .nodes
            .get(index)
            .ok_or("invalid actual graph reference")?;
        let position = nodes.len();
        seen.insert(index, position);
        nodes.push(Value::Null);
        let fields = match actual {
            JsonNode::Null => json!({"kind":text("null")}),
            JsonNode::Integer(value) => {
                json!({"kind":text("int"),"value":{"type":"int","value":value.to_string()}})
            }
            JsonNode::Value(_) => {
                return Err(
                    "metadata-backed JSON node outside reviewed identity observation".into(),
                );
            }
            JsonNode::Array(children) => {
                let projected = children
                    .iter()
                    .map(|child| visit(graph, *child, seen, nodes).map(integer))
                    .collect::<Result<Vec<_>, _>>()?;
                json!({"kind":text("array"),"children":{"type":"array","value":projected}})
            }
        };
        nodes[position] = json!({"type":"object","value":fields});
        Ok(position)
    }
    let mut seen = std::collections::HashMap::new();
    let mut nodes = Vec::new();
    let root = visit(graph, graph.root, &mut seen, &mut nodes)?;
    if seen.len() != graph.nodes.len() {
        return Err("unreachable actual graph nodes cannot be hidden".into());
    }
    Ok(
        json!({"type":"object","value":{"root":integer(root),"nodes":{"type":"array","value":nodes}}}),
    )
}
#[derive(Default)]
struct State {
    events: Vec<Value>,
    violations: Vec<String>,
    operation: usize,
    raw_calls: Vec<Value>,
    raw_assertions: Vec<Value>,
    raw_errors: Vec<Value>,
    raw_identity: Vec<Value>,
}
pub struct Recorder {
    case: Value,
    state: Mutex<State>,
}
impl Recorder {
    pub fn new(case_id: &str) -> Arc<Self> {
        let plan: Value = serde_json::from_str(include_str!(
            "../../../tests/parity/discovery/json-singleton-observation-design.json"
        ))
        .unwrap();
        let case = plan["cases"]
            .as_array()
            .unwrap()
            .iter()
            .find(|case| case["case_id"] == case_id)
            .expect("explicit reviewed case")
            .clone();
        Arc::new(Self {
            case,
            state: Mutex::new(State::default()),
        })
    }
    fn append(&self, label: String, kind: &str, actual: Value) {
        let mut state = self.state.lock().unwrap();
        let expected = &self.case["stages"][state.events.len()];
        if expected["label"] != label || expected["kind"] != kind {
            state
                .violations
                .push(format!("unexpected JSON/identity stage {label} ({kind})"));
        }
        if kind == "interaction" {
            if self.case["family"] == "json" {
                if actual["value"]["service"] != text("json")
                    || actual["value"]["method"] != text("encode")
                {
                    state
                        .violations
                        .push("JSON method/service route differs".into());
                }
            } else if actual["value"]["requested_service"]
                != text(self.case["source_requested_service"].as_str().unwrap())
            {
                state
                    .violations
                    .push("identity service request differs".into());
            }
        }
        state
            .events
            .push(json!({"label":label,"kind":kind,"actual":actual}));
    }
    fn violation(&self, message: String) {
        self.state.lock().unwrap().violations.push(message);
    }
    fn encode(
        &self,
        graph: &JsonGraph,
        invoke: impl FnOnce() -> Result<Option<String>, Error>,
    ) -> Result<Option<String>, Error> {
        let prefix = {
            let mut state = self.state.lock().unwrap();
            state.operation += 1;
            state.raw_calls.push(raw_graph(graph));
            format!(
                "{}::operation:{}",
                self.case["case_id"].as_str().unwrap(),
                state.operation
            )
        };
        let projected = match project_graph(graph) {
            Ok(v) => v,
            Err(error) => {
                self.violation(error);
                text("unrepresentable actual graph; see raw input")
            }
        };
        self.append(prefix.clone()+":input","interaction",json!({"type":"object","value":{"service":text("json"),"method":text("encode"),"arguments":{"type":"array","value":[projected]}}}));
        let result = invoke();
        match &result {
            Ok(value) => self.append(prefix + ":outcome", "return", nullable(value)),
            Err(error) => {
                self.state.lock().unwrap().raw_errors.push(
                    json!({"debug":format!("{error:?}"),"origin":format!("{:?}",error.origin())}),
                );
                self.append(prefix + ":outcome", "exception", observed_error(error));
            }
        }
        result
    }
    pub fn snapshot(&self) -> Value {
        let s = self.state.lock().unwrap();
        json!({"case_id":self.case["case_id"],"events":s.events,"violations":s.violations,"raw_calls":s.raw_calls,"raw_assertions":s.raw_assertions,"raw_errors":s.raw_errors,"raw_identity":s.raw_identity,"integrity_passed":s.violations.is_empty()&&s.events.len()==self.case["stages"].as_array().unwrap().len()})
    }
}
fn observed_error(error: &Error) -> Value {
    json!({"type":"error","value":{"class":format!("jwallet::{:?}/{:?}",error.kind(),error.origin()),"code":error.code(),"message":error.message(),"previous":error.previous().map(observed_error)}})
}
pub struct ObservedJson {
    inner: Arc<JsonService>,
    recorder: Arc<Recorder>,
}
impl ObservedJson {
    pub fn new(inner: laravel::container::Inject<JsonService>, recorder: Arc<Recorder>) -> Self {
        Self {
            inner: inner.into(),
            recorder,
        }
    }
    pub fn encode(&self, graph: &JsonGraph) -> Result<Option<String>, Error> {
        self.recorder.encode(graph, || self.inner.encode(graph))
    }
}
pub trait Actual {
    fn typed(&self) -> Value;
}
impl Actual for Option<String> {
    fn typed(&self) -> Value {
        nullable(self)
    }
}
impl Actual for bool {
    fn typed(&self) -> Value {
        boolean(*self)
    }
}
pub fn assertion<T: Actual>(r: &Recorder, label: &str, actual: &T) {
    r.append(label.into(), "assertion", actual.typed());
}
pub fn json_assertion(r: &Recorder, label: &str, encoded: &str, actual: bool) {
    r.state
        .lock()
        .unwrap()
        .raw_assertions
        .push(json!({"label":label,"cast_string":encoded}));
    assertion(r, label, &actual);
}
pub fn identity<T: ?Sized>(
    r: &Recorder,
    label: &str,
    service: &str,
    first: &T,
    second: &T,
) -> bool {
    let same = std::ptr::eq(first, second);
    r.state.lock().unwrap().raw_identity.push(json!({"type":std::any::type_name::<T>(),"first":format!("{first:p}"),"second":format!("{second:p}"),"identity_equal":same}));
    let prefix = r.case["case_id"].as_str().unwrap();
    r.append(format!("{prefix}::resolution_pair:observed"),"interaction",json!({"type":"object","value":{"requested_service":text(service),"identity_equal":boolean(same)}}));
    assertion(r, label, &same);
    same
}
pub fn create_app(case_id: &'static str) -> laravel::Application {
    let recorder = Recorder::new(case_id);
    crate::support::app_builder()
        .with_services(move |services| {
            let recorder = recorder.clone();
            services.singleton_as(move |_| {
                let recorder = recorder.clone();
                async move { Ok(recorder) }
            });
        })
        .create()
}
pub struct Guard {
    recorder: Arc<Recorder>,
    path: Option<std::path::PathBuf>,
}
impl Guard {
    pub async fn enter() -> Self {
        Self {
            recorder: laravel::resolve::<Recorder>().await.unwrap().into(),
            path: std::env::var_os("JWALLET_JSON_IDENTITY_TRACE_PATH").map(Into::into),
        }
    }
    pub fn recorder(&self) -> Arc<Recorder> {
        self.recorder.clone()
    }
}
impl Drop for Guard {
    fn drop(&mut self) {
        let Some(path) = &self.path else { return };
        let panicking = std::thread::panicking();
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let value = self.recorder.snapshot();
            let bytes = serde_json::to_vec(&value).map_err(|e| e.to_string())?;
            std::fs::write(path, bytes).map_err(|e| e.to_string())
        }));
        let error = match result {
            Ok(Ok(())) => return,
            Ok(Err(e)) => e,
            Err(_) => "trace snapshot/serialization panicked".into(),
        };
        if panicking {
            let _ = std::io::Write::write_all(
                &mut std::io::stderr().lock(),
                format!("JSON/identity output integrity failure: {error}\n").as_bytes(),
            );
        } else {
            panic!("JSON/identity output integrity failure: {error}");
        }
    }
}
macro_rules! observed_eq {
    ($r:expr,$label:expr,$actual:expr,$expected:expr $(,)?) => {{
        match (&$actual, &$expected) {
            (a, e) => {
                crate::observer::assertion($r, $label, a);
                assert_eq!(a, e);
            }
        }
    }};
}
pub(crate) use observed_eq;
#[cfg(test)]
mod checks {
    use super::*;
    const JSON: &str =
        "Bavix\\Wallet\\Test\\Units\\Service\\JsonServiceTest::test_json_encode_success";
    const ID: &str = "Bavix\\Wallet\\Test\\Units\\Service\\SingletonTest::test_cart";
    #[test]
    fn equal_unshared_arrays_are_not_merged_with_real_shared_nodes() {
        let shared = JsonGraph {
            root: 0,
            nodes: vec![
                JsonNode::Array(vec![1, 1]),
                JsonNode::Array(vec![2]),
                JsonNode::Integer(1),
            ],
        };
        let distinct = JsonGraph {
            root: 0,
            nodes: vec![
                JsonNode::Array(vec![1, 3]),
                JsonNode::Array(vec![2]),
                JsonNode::Integer(1),
                JsonNode::Array(vec![4]),
                JsonNode::Integer(1),
            ],
        };
        assert_ne!(
            project_graph(&shared).unwrap(),
            project_graph(&distinct).unwrap()
        );
    }
    #[test]
    fn malformed_or_unreachable_transport_does_not_replace_actual_result() {
        let real = JsonService::new();
        for graph in [
            JsonGraph {
                root: 99,
                nodes: vec![],
            },
            JsonGraph {
                root: 0,
                nodes: vec![
                    JsonNode::Array(vec![1]),
                    JsonNode::Integer(1),
                    JsonNode::Null,
                ],
            },
        ] {
            let recorder = Recorder::new(JSON);
            let actual = recorder.encode(&graph, || real.encode(&graph));
            assert!(
                !recorder.snapshot()["violations"]
                    .as_array()
                    .unwrap()
                    .is_empty()
            );
            assert_eq!(recorder.snapshot()["integrity_passed"], false);
            if graph.root == 99 {
                assert_eq!(actual.unwrap_err().code(), "invalid_json_graph");
            } else {
                assert_eq!(actual.unwrap(), Some("[1]".into()));
            }
        }
    }
    #[test]
    fn output_write_failure_and_existing_panic_are_fail_closed() {
        let path = std::env::temp_dir()
            .join(format!(
                "jwallet-absent-json-identity-{}",
                std::process::id()
            ))
            .join("trace.json");
        assert!(!path.exists());
        let plain = std::panic::catch_unwind(|| {
            let _guard = Guard {
                recorder: Recorder::new(JSON),
                path: Some(path.clone()),
            };
        });
        assert!(plain.is_err());
        for poison in [false, true] {
            let recorder = Recorder::new(JSON);
            if poison {
                let copy = recorder.clone();
                let _ = std::thread::spawn(move || {
                    let _lock = copy.state.lock().unwrap();
                    panic!("poison trace recorder");
                })
                .join();
            }
            let failure = std::panic::catch_unwind(|| {
                let _guard = Guard {
                    recorder,
                    path: Some(path.clone()),
                };
                panic!("original JSON identity failure");
            })
            .unwrap_err();
            assert_eq!(
                failure.downcast_ref::<&str>(),
                Some(&"original JSON identity failure")
            );
        }
    }
    struct InterfaceMarker;
    impl jwallet::json::JsonOperations for InterfaceMarker {
        fn encode(&self, graph: &JsonGraph) -> Result<Option<String>, Error> {
            if matches!(graph.nodes.get(graph.root), Some(JsonNode::Null)) {
                Err(Error::from_parts(
                    jwallet::ErrorKind::External,
                    "actual interface marker error",
                    "interface-marker",
                    jwallet::ErrorOrigin::External,
                    None,
                ))
            } else {
                Ok(Some("interface marker".into()))
            }
        }
    }
    fn marker_app() -> laravel::Application {
        crate::support::app_builder()
            .with_services(|services| {
                services.singleton_as(async |_| {
                    Ok(Arc::new(InterfaceMarker) as Arc<dyn jwallet::json::JsonOperations>)
                });
            })
            .create()
    }
    #[laravel::test(app=marker_app)]
    async fn original_concrete_resolution_is_preserved_under_interface_override(
        _app: laravel::Application,
    ) {
        let actual = laravel::resolve::<JsonService>().await.unwrap();
        let pointer = std::ptr::from_ref(&*actual);
        let observed = ObservedJson::new(actual, Recorder::new(JSON));
        assert!(std::ptr::eq(pointer, std::ptr::from_ref(&*observed.inner)));
        let interface = laravel::resolve::<dyn jwallet::json::JsonOperations>()
            .await
            .unwrap();
        let array = JsonGraph {
            root: 0,
            nodes: vec![JsonNode::Array(vec![1]), JsonNode::Integer(1)],
        };
        assert_eq!(
            interface.encode(&array).unwrap(),
            Some("interface marker".into())
        );
        assert_eq!(observed.encode(&array).unwrap(), Some("[1]".into()));
        let null = JsonGraph {
            root: 0,
            nodes: vec![JsonNode::Null],
        };
        assert_eq!(
            interface.encode(&null).unwrap_err().code(),
            "interface-marker"
        );
        assert_eq!(observed.encode(&null).unwrap(), None);
    }
    #[test]
    fn metadata_nodes_are_retained_raw_and_rejected_by_legacy_identity_projection() {
        let value = json!({"amount":"9007199254740993","nested":[false,null]});
        let graph = JsonGraph {
            root: 0,
            nodes: vec![JsonNode::Array(vec![1]), JsonNode::Value(value.clone())],
        };
        assert_eq!(
            raw_graph(&graph)["nodes"][1],
            json!({"kind":"value","value":value})
        );
        assert_eq!(
            project_graph(&graph).unwrap_err(),
            "metadata-backed JSON node outside reviewed identity observation"
        );
        let root = JsonGraph {
            root: 0,
            nodes: vec![JsonNode::Value(Value::Null)],
        };
        assert_eq!(
            project_graph(&root).unwrap_err(),
            "JSON root outside source null/array carrier"
        );
    }
    #[test]
    fn graph_inputs_are_actual_and_reference_aware() {
        let graph = JsonGraph {
            root: 0,
            nodes: vec![JsonNode::Array(vec![1, 0]), JsonNode::Integer(1)],
        };
        let projected = project_graph(&graph).unwrap();
        assert_eq!(
            projected["value"]["nodes"]["value"][0]["value"]["children"]["value"],
            json!([integer(1), integer(0)])
        );
        let mut changed = graph.clone();
        changed.nodes[0] = JsonNode::Array(vec![1]);
        assert_ne!(project_graph(&changed).unwrap(), projected);
    }
    #[test]
    fn forwarded_actual_return_and_error_once() {
        let r = Recorder::new(JSON);
        let graph = JsonGraph {
            root: 0,
            nodes: vec![JsonNode::Null],
        };
        let mut calls = 0;
        let returned = r
            .encode(&graph, || {
                calls += 1;
                Ok(Some("marker".into()))
            })
            .unwrap();
        assert_eq!(calls, 1);
        assert_eq!(returned.as_deref(), Some("marker"));
        assert_eq!(r.snapshot()["events"][1]["actual"], text("marker"));
        let error = r
            .encode(&graph, || {
                Err(Error::from_parts(
                    jwallet::ErrorKind::External,
                    "actual error",
                    "marker",
                    jwallet::ErrorOrigin::External,
                    None,
                ))
            })
            .unwrap_err();
        assert_eq!(error.code(), "marker");
    }
    #[test]
    fn identity_comes_from_actual_retained_referents() {
        let r = Recorder::new(ID);
        let first = Arc::new(1_u8);
        let second = Arc::new(1_u8);
        let label = format!("{ID}::checkpoint:1");
        assert!(!identity(
            &r,
            &label,
            "Bavix\\Wallet\\Objects\\Cart",
            &*first,
            &*second
        ));
        assert_eq!(
            r.snapshot()["events"][0]["actual"]["value"]["identity_equal"],
            boolean(false)
        );
        assert!(identity(
            &r,
            &label,
            "Bavix\\Wallet\\Objects\\Cart",
            &*first,
            &*first
        ));
    }
}
