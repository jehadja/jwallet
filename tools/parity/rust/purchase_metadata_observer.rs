//! Single-forward Purchase source observations; no model or configuration behavior.
use serde_json::{Value, json};
use std::sync::{Arc, Mutex};

pub const CASE: &str =
    "Bavix\\Wallet\\Test\\Units\\Domain\\ModelTableTest::test_purchase_table_name";
#[derive(Default)]
struct State {
    events: Vec<Value>,
    violations: Vec<String>,
    raw_calls: Vec<Value>,
    raw_assertions: Vec<Value>,
}
pub struct Recorder {
    state: Mutex<State>,
}
impl Recorder {
    pub fn new() -> Arc<Self> {
        Arc::new(Self {
            state: Mutex::new(State::default()),
        })
    }
    pub fn snapshot(&self) -> Value {
        let state = self.state.lock().unwrap();
        json!({"case_id":CASE,"events":state.events,"violations":state.violations,
            "raw_calls":state.raw_calls,"raw_assertions":state.raw_assertions,"raw_errors":[],
            "native_thread_panicking":std::thread::panicking(),
            "integrity_passed":state.violations.is_empty() && state.events.len()==3})
    }
    fn append(&self, suffix: &str, kind: &str, actual: Value) {
        let mut state = self.state.lock().unwrap();
        let stages = [
            ("interaction:1", "interaction"),
            ("return:1", "return"),
            ("checkpoint:1", "assertion"),
        ];
        if stages.get(state.events.len()) != Some(&(suffix, kind)) {
            state
                .violations
                .push(format!("unexpected Purchase stage {suffix}/{kind}"));
        }
        state
            .events
            .push(json!({"label":format!("{CASE}::{suffix}"),"kind":kind,"actual":actual}));
    }
    fn request(&self) {
        // Declared source request annotation, not actual object class/allocation data.
        let request = json!({"type":"object","value":{
            "requested_model":{"type":"string","value":"Bavix\\Wallet\\Models\\Purchase"},
            "method":{"type":"string","value":"getTable"},
            "arguments":{"type":"array","value":[]}}});
        self.state.lock().unwrap().raw_calls.push(request.clone());
        self.append("interaction:1", "interaction", request);
    }
}
pub async fn observe_get_table<F, Fut>(recorder: &Recorder, invoke: F) -> String
where
    F: FnOnce() -> Fut,
    Fut: std::future::Future<Output = String>,
{
    recorder.request();
    // Preserve the exact source resolve/unwrap/getter expression and its panic.
    // No SDK cause is available from an unwinding String-returning future here.
    let actual = invoke().await;
    recorder.append(
        "return:1",
        "return",
        json!({"type":"string","value":actual}),
    );
    actual
}
pub fn assertion(recorder: &Recorder, actual: &str) {
    let projected = json!({"type":"string","value":actual});
    recorder
        .state
        .lock()
        .unwrap()
        .raw_assertions
        .push(projected.clone());
    recorder.append("checkpoint:1", "assertion", projected);
}
macro_rules! observed_eq {
    ($recorder:expr, $actual:expr, $expected:expr $(,)?) => {{
        let __actual = $actual;
        let __expected = $expected;
        $crate::observer::assertion($recorder, &__actual);
        assert_eq!(__actual, __expected);
    }};
}
pub(crate) use observed_eq;

pub fn instrument_builder(
    builder: laravel::foundation::ApplicationBuilder,
) -> laravel::Application {
    let recorder = Recorder::new();
    builder
        .with_services(move |services| {
            let recorder = recorder.clone();
            services.singleton_as(move |_| {
                let recorder = recorder.clone();
                async move { Ok(recorder) }
            });
        })
        .create()
}
pub fn create_app() -> laravel::Application {
    instrument_builder(crate::support::app_builder())
}
pub struct Guard {
    recorder: Arc<Recorder>,
    path: Option<std::path::PathBuf>,
}
impl Guard {
    pub async fn enter() -> Self {
        Self {
            recorder: laravel::resolve::<Recorder>().await.unwrap().into(),
            path: std::env::var_os("JWALLET_PURCHASE_TRACE_PATH").map(Into::into),
        }
    }
    pub fn recorder(&self) -> Arc<Recorder> {
        self.recorder.clone()
    }
}
impl Drop for Guard {
    fn drop(&mut self) {
        let Some(path) = &self.path else {
            return;
        };
        let panicking = std::thread::panicking();
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let bytes = serde_json::to_vec(&self.recorder.snapshot()).map_err(|e| e.to_string())?;
            std::fs::write(path, bytes).map_err(|e| e.to_string())
        }));
        let error = match result {
            Ok(Ok(())) => return,
            Ok(Err(error)) => error,
            Err(_) => "trace snapshot/serialization panicked".into(),
        };
        if panicking {
            let _ = std::io::Write::write_all(
                &mut std::io::stderr().lock(),
                format!("purchase output integrity failure: {error}\n").as_bytes(),
            );
        } else {
            panic!("purchase output integrity failure: {error}");
        }
    }
}
#[cfg(test)]
#[path = "purchase_metadata_controls.rs"]
mod controls;
