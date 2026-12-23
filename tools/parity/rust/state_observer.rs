//! Observation of real standalone state operations; no state implementation.
use jwallet::{
    Error, ErrorKind, ErrorOrigin,
    state::{StateEntry, StateFields, StateSnapshot, TransactionStateService, WalletKey},
};
use serde_json::{Value, json};
use std::sync::{Arc, Mutex};

pub fn text(value: &str) -> Value {
    json!({"type":"string","value":value})
}
fn integer(value: i64) -> Value {
    json!({"type":"int","value":value.to_string()})
}
fn key(value: &str) -> Value {
    match value.parse::<i64>() {
        Ok(number) if number.to_string() == value => integer(number),
        _ => text(value),
    }
}
fn php_array(entries: Vec<(String, Value)>) -> Value {
    let mut seen = std::collections::HashSet::new();
    let mut list = true;
    let mapped: Vec<Value> = entries
        .into_iter()
        .enumerate()
        .map(|(index, (name, value))| {
            let key = key(&name);
            assert!(seen.insert(key.to_string()), "duplicate PHP output key");
            list &= key == integer(index.try_into().expect("bounded observation length"));
            json!({"key":key,"value":value})
        })
        .collect();
    if list {
        json!({"type":"array","value":mapped.iter().map(|row|row["value"].clone()).collect::<Vec<_>>()})
    } else {
        json!({"type":"map","value":mapped})
    }
}
pub trait Actual {
    fn typed(&self, recorder: &Recorder) -> Value;
}
impl Actual for str {
    fn typed(&self, _: &Recorder) -> Value {
        text(self)
    }
}
impl Actual for &str {
    fn typed(&self, _: &Recorder) -> Value {
        text(self)
    }
}
impl Actual for String {
    fn typed(&self, _: &Recorder) -> Value {
        text(self)
    }
}
impl Actual for bool {
    fn typed(&self, _: &Recorder) -> Value {
        json!({"type":"bool","value":self})
    }
}
impl Actual for usize {
    fn typed(&self, _: &Recorder) -> Value {
        json!({"type":"int","value":self.to_string()})
    }
}
impl Actual for () {
    fn typed(&self, _: &Recorder) -> Value {
        json!({"type":"null"})
    }
}
impl Actual for WalletKey {
    fn typed(&self, _: &Recorder) -> Value {
        match self {
            Self::Integer(v) => integer(*v),
            Self::Text(v) => text(v),
        }
    }
}
impl Actual for StateFields {
    fn typed(&self, _: &Recorder) -> Value {
        php_array(self.iter().map(|(k, v)| (k.clone(), text(v))).collect())
    }
}
impl Actual for StateEntry {
    fn typed(&self, r: &Recorder) -> Value {
        php_array(vec![
            ("walletId".into(), self.wallet_id.typed(r)),
            ("before".into(), self.before.typed(r)),
            ("after".into(), self.after.typed(r)),
        ])
    }
}
impl Actual for StateSnapshot {
    fn typed(&self, r: &Recorder) -> Value {
        php_array(self.iter().map(|(k, v)| (k.clone(), v.typed(r))).collect())
    }
}
impl Actual for ErrorKind {
    fn typed(&self, r: &Recorder) -> Value {
        let state = r.state.lock().unwrap();
        observed_error(
            state
                .last_error
                .as_ref()
                .expect("checkpoint requires actual forwarded error"),
        )
    }
}
pub fn observed_error(error: &Error) -> Value {
    let class =
        if error.kind() == ErrorKind::StateNotFound && error.origin() == ErrorOrigin::Package {
            "Bavix\\Wallet\\Internal\\Exceptions\\StateNotFoundException".into()
        } else {
            format!("jwallet::{:?}/{:?}", error.kind(), error.origin())
        };
    json!({"type":"error","value":{"class":class,"message":error.message(),"code":error.code(),"previous":error.previous().map(observed_error)}})
}
#[derive(Default)]
struct State {
    events: Vec<Value>,
    violations: Vec<String>,
    operation: usize,
    last_error: Option<Error>,
    raw_errors: Vec<Value>,
}
pub struct Recorder {
    case: Value,
    state: Mutex<State>,
}
impl Recorder {
    pub fn new(case_id: &str) -> Arc<Self> {
        let plan: Value = serde_json::from_str(include_str!(
            "../../../tests/parity/discovery/state-observation-plan.json"
        ))
        .unwrap();
        let case = plan["cases"]
            .as_array()
            .unwrap()
            .iter()
            .find(|c| c["case_id"] == case_id)
            .expect("reviewed state case")
            .clone();
        Arc::new(Self {
            case,
            state: Mutex::new(State::default()),
        })
    }
    fn append(&self, label: String, kind: &str, actual: Value) {
        let mut state = self.state.lock().unwrap();
        let index = state.events.len();
        let expected = &self.case["stages"][index];
        if expected["label"] != label || expected["kind"] != kind {
            state
                .violations
                .push(format!("unexpected stage {label} ({kind})"));
        }
        if kind == "interaction"
            && (expected["method"] != actual["value"]["method"]["value"]
                || actual["value"]["service"] != text("transaction_state"))
        {
            state.violations.push("state method order mismatch".into());
        }
        state
            .events
            .push(json!({"label":label,"kind":kind,"actual":actual}));
    }
    fn call<T: Actual>(
        &self,
        method: &str,
        args: Vec<Value>,
        invoke: impl FnOnce() -> Result<T, Error>,
    ) -> Result<T, Error> {
        let prefix = {
            let mut state = self.state.lock().unwrap();
            state.operation += 1;
            format!(
                "{}::operation:{}",
                self.case["case_id"].as_str().unwrap(),
                state.operation
            )
        };
        self.append(prefix.clone()+":input","interaction",json!({"type":"object","value":{"service":text("transaction_state"),"method":text(method),"arguments":{"type":"array","value":args}}}));
        let result = invoke();
        match &result {
            Ok(value) => self.append(prefix + ":outcome", "return", value.typed(self)),
            Err(error) => {
                {
                    let mut state = self.state.lock().unwrap();
                    state.last_error = Some(error.clone());
                    state.raw_errors.push(json!({"kind":format!("{:?}",error.kind()),"origin":format!("{:?}",error.origin()),"debug":format!("{error:?}")}));
                }
                self.append(prefix + ":outcome", "exception", observed_error(error));
            }
        }
        result
    }
    pub fn snapshot(&self) -> Value {
        let state = self.state.lock().unwrap();
        json!({"case_id":self.case["case_id"],"events":state.events,"raw_errors":state.raw_errors,"violations":state.violations,"integrity_passed":state.violations.is_empty()&&state.events.len()==self.case["stages"].as_array().unwrap().len()})
    }
}
pub fn assertion<T: Actual + ?Sized>(r: &Recorder, label: &str, actual: &T) {
    let value = actual.typed(r);
    let kind = if value["type"] == "error" {
        "exception"
    } else {
        "assertion"
    };
    r.append(label.into(), kind, value);
}
pub struct ObservedState {
    inner: TransactionStateService,
    recorder: Arc<Recorder>,
}
impl ObservedState {
    pub fn new(inner: TransactionStateService, recorder: Arc<Recorder>) -> Self {
        Self { inner, recorder }
    }
    pub fn has(&self, uuid: &str) -> bool {
        self.recorder
            .call("has", vec![text(uuid)], || Ok(self.inner.has(uuid)))
            .unwrap()
    }
    pub fn push(
        &mut self,
        uuid: &str,
        wallet_id: WalletKey,
        before: StateFields,
        after: StateFields,
    ) {
        let args = vec![
            text(uuid),
            wallet_id.typed(&self.recorder),
            before.typed(&self.recorder),
            after.typed(&self.recorder),
        ];
        self.recorder
            .call("push", args, || {
                self.inner.push(uuid, wallet_id, before, after);
                Ok(())
            })
            .unwrap();
    }
    pub fn before(&self, uuid: &str) -> Result<StateFields, Error> {
        self.recorder
            .call("before", vec![text(uuid)], || self.inner.before(uuid))
    }
    pub fn after(&self, uuid: &str) -> Result<StateFields, Error> {
        self.recorder
            .call("after", vec![text(uuid)], || self.inner.after(uuid))
    }
    pub fn snapshot(&self) -> StateSnapshot {
        self.recorder
            .call("snapshot", vec![], || Ok(self.inner.snapshot()))
            .unwrap()
    }
    pub fn rollback(&mut self, snapshot: StateSnapshot) {
        let args = vec![snapshot.typed(&self.recorder)];
        self.recorder
            .call("rollback", args, || {
                self.inner.rollback(snapshot);
                Ok(())
            })
            .unwrap();
    }
    pub fn reset(&mut self) {
        self.recorder
            .call("reset", vec![], || {
                self.inner.reset();
                Ok(())
            })
            .unwrap();
    }
}
pub struct Guard {
    recorder: Arc<Recorder>,
    path: Option<std::path::PathBuf>,
}
impl Guard {
    pub fn new(recorder: Arc<Recorder>) -> Self {
        Self {
            recorder,
            path: std::env::var_os("JWALLET_STATE_TRACE_PATH").map(Into::into),
        }
    }
}
impl Drop for Guard {
    fn drop(&mut self) {
        let Some(path) = &self.path else {
            return;
        };
        let already_panicking = std::thread::panicking();
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let value = self.recorder.snapshot();
            let bytes = serde_json::to_vec(&value).map_err(|error| error.to_string())?;
            std::fs::write(path, bytes).map_err(|error| error.to_string())
        }));
        let error = match result {
            Ok(Ok(())) => return,
            Ok(Err(error)) => error,
            Err(_) => "trace snapshot/serialization panicked".into(),
        };
        if already_panicking {
            let _ = std::io::Write::write_all(
                &mut std::io::stderr().lock(),
                format!("state observation output integrity failure: {error}\n").as_bytes(),
            );
        } else {
            panic!("state observation output integrity failure: {error}");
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
macro_rules! observed_bool {
    ($r:expr,$label:expr,$actual:expr,$expected:expr) => {{
        let actual = $actual;
        crate::observer::assertion($r, $label, &actual);
        assert_eq!(actual, $expected);
    }};
}
pub(crate) use {observed_bool, observed_eq};
#[cfg(test)]
mod checks {
    use super::*;
    const CASE: &str = "Bavix\\Wallet\\Test\\Units\\Internal\\Service\\TransactionStateServiceTest::test_push_and_has";
    #[test]
    fn explicit_output_failure_is_not_green() {
        let r = Recorder::new(CASE);
        let failure = std::panic::catch_unwind(|| {
            let _guard = Guard {
                recorder: r,
                path: Some(std::path::PathBuf::from(
                    "/definitely-absent-jwallet-state-output/file",
                )),
            };
        });
        assert!(failure.is_err());
    }
    #[test]
    fn existing_panic_survives_write_and_poison_failures() {
        for poison in [false, true] {
            let r = Recorder::new(CASE);
            if poison {
                let copy = r.clone();
                let _ = std::thread::spawn(move || {
                    let _lock = copy.state.lock().unwrap();
                    panic!("poison recorder");
                })
                .join();
            }
            let failure = std::panic::catch_unwind(|| {
                let _guard = Guard {
                    recorder: r,
                    path: Some(std::path::PathBuf::from(
                        "/definitely-absent-jwallet-state-output/file",
                    )),
                };
                panic!("original source failure");
            })
            .unwrap_err();
            assert_eq!(
                failure.downcast_ref::<&str>(),
                Some(&"original source failure")
            );
        }
    }
    #[test]
    fn actual_return_is_forwarded_once() {
        let r = Recorder::new(CASE);
        let mut calls = 0;
        let result = r
            .call("has", vec![text("marker")], || {
                calls += 1;
                Ok(false)
            })
            .unwrap();
        assert!(!result);
        assert_eq!(calls, 1);
        let snapshot = r.snapshot();
        assert_eq!(
            snapshot["events"][0]["actual"]["value"]["arguments"]["value"][0],
            text("marker")
        );
        assert_eq!(
            snapshot["events"][1]["actual"],
            json!({"type":"bool","value":false})
        );
    }
    #[test]
    fn actual_error_retains_outer_identity() {
        let r = Recorder::new(CASE);
        let error = Error::from_parts(
            ErrorKind::StateNotFound,
            "marker",
            "custom",
            ErrorOrigin::External,
            None,
        );
        let returned = r
            .call::<bool>("has", vec![text("u")], || Err(error))
            .unwrap_err();
        assert_eq!(returned.message(), "marker");
        assert_eq!(
            r.snapshot()["events"][1]["actual"]["value"]["code"],
            "custom"
        );
        assert_ne!(
            observed_error(&returned)["value"]["class"],
            "Bavix\\Wallet\\Internal\\Exceptions\\StateNotFoundException"
        );
    }
    #[test]
    fn numeric_maps_and_lists_preserve_payload_tags() {
        let r = Recorder::new(CASE);
        let one = vec![(
            "0".into(),
            StateEntry {
                wallet_id: WalletKey::Text("0".into()),
                before: vec![("0".into(), "x".into()), ("1".into(), "y".into())],
                after: vec![],
            },
        )];
        let value = one.typed(&r);
        assert_eq!(value["type"], "array");
        assert_eq!(value["value"][0]["value"][0]["value"], text("0"));
        assert_eq!(value["value"][0]["value"][1]["value"]["type"], "array");
        let nonlist = php_array(vec![
            ("01".into(), text("x")),
            ("-0".into(), text("y")),
            ("9223372036854775808".into(), text("z")),
        ]);
        assert_eq!(nonlist["type"], "map");
        assert_eq!(nonlist["value"][0]["key"], text("01"));
    }
    #[test]
    #[should_panic(expected = "duplicate PHP output key")]
    fn duplicate_output_keys_rejected() {
        php_array(vec![("a".into(), text("x")), ("a".into(), text("y"))]);
    }
    #[test]
    fn missing_extra_or_wrong_operation_never_complete() {
        let r = Recorder::new(CASE);
        assert_eq!(r.snapshot()["integrity_passed"], false);
        r.call("before", vec![text("u")], || Ok(false)).unwrap();
        assert_eq!(r.snapshot()["integrity_passed"], false);
        assert!(!r.snapshot()["violations"].as_array().unwrap().is_empty());
        for _ in 0..6 {
            r.call("has", vec![], || Ok(false)).unwrap();
        }
        assert_eq!(r.snapshot()["integrity_passed"], false);
    }
}
