//! Bool/unit observations with structural reports, requested output and local host wiring.
use serde_json::{Value, json};
use std::sync::Mutex;

const CASE: &str =
    "Bavix\\Wallet\\Test\\Units\\Service\\WalletConfigureTest::test_ignore_migrations";

mod sealed {
    pub trait Sealed {}
    impl Sealed for bool {}
    impl Sealed for () {}
}

/// Restricted actual return domain of the source getters and void mutators.
pub trait ObservedReturn: sealed::Sealed {
    fn observed_value(&self) -> Value;
}
impl ObservedReturn for bool {
    fn observed_value(&self) -> Value {
        json!({"type": "bool", "value": *self})
    }
}
impl ObservedReturn for () {
    fn observed_value(&self) -> Value {
        json!({"type": "null"})
    }
}

#[derive(Default)]
pub struct Recorder {
    events: Mutex<Vec<Value>>,
}
impl Recorder {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn snapshot(&self) -> Value {
        Value::Array(self.events.lock().unwrap().clone())
    }

    fn append(&self, suffix: &str, ordinal: usize, kind: &str, actual: Value) {
        self.events.lock().unwrap().push(json!({
            "label": format!("{CASE}::{suffix}:{ordinal}"),
            "kind": kind,
            "actual": actual
        }));
    }
}

pub fn observe_call<R: ObservedReturn>(
    recorder: &Recorder,
    ordinal: usize,
    source_method: &str,
    invoke: impl FnOnce() -> R,
) -> R {
    // This annotation describes the source call, not a runtime object class.
    recorder.append(
        "interaction",
        ordinal,
        "interaction",
        json!({"type": "object", "value": {
            "source_type": {"type": "string", "value": "Bavix\\Wallet\\WalletConfigure"},
            "method": {"type": "string", "value": source_method},
            "arguments": {"type": "array", "value": []}
        }}),
    );
    // append's guard is gone before the actual callback. A panic leaves only
    // the prior interaction and propagates its original payload unchanged.
    let actual = invoke();
    recorder.append("return", ordinal, "return", actual.observed_value());
    actual
}

pub fn checkpoint(recorder: &Recorder, ordinal: usize, actual: bool) -> bool {
    recorder.append("checkpoint", ordinal, "assertion", actual.observed_value());
    actual
}

impl Recorder {
    pub fn report(&self) -> Value {
        let events = self.snapshot();
        let actual_events = events.as_array().expect("snapshot stores an event array");
        let stages = [
            ("interaction", 1, Some("isRunsMigrations")),
            ("return", 1, None),
            ("checkpoint", 1, None),
            ("interaction", 2, Some("ignoreMigrations")),
            ("return", 2, None),
            ("interaction", 3, Some("isRunsMigrations")),
            ("return", 3, None),
            ("checkpoint", 2, None),
            ("interaction", 4, Some("reset")),
            ("return", 4, None),
            ("interaction", 5, Some("isRunsMigrations")),
            ("return", 5, None),
            ("checkpoint", 3, None),
        ];
        let mut detected_violations = Vec::new();
        if actual_events.len() != stages.len() {
            detected_violations.push(format!(
                "expected {} events, found {}",
                stages.len(),
                actual_events.len()
            ));
        }
        for (index, (suffix, ordinal, source_method)) in stages.into_iter().enumerate() {
            let Some(event) = actual_events.get(index) else {
                continue;
            };
            let kind = if suffix == "checkpoint" {
                "assertion"
            } else {
                suffix
            };
            let label = format!("{CASE}::{suffix}:{ordinal}");
            if !event.as_object().is_some_and(|object| object.len() == 3)
                || event["label"].as_str() != Some(label.as_str())
                || event["kind"].as_str() != Some(kind)
            {
                detected_violations.push(format!("event {} frame mismatch", index + 1));
            }
            let actual = &event["actual"];
            let valid_payload = match (suffix, ordinal) {
                ("interaction", _) => {
                    actual
                        == &json!({"type": "object", "value": {
                            "source_type": {"type": "string", "value": "Bavix\\Wallet\\WalletConfigure"},
                            "method": {"type": "string", "value": source_method.unwrap()},
                            "arguments": {"type": "array", "value": []}
                        }})
                }
                ("return", 2 | 4) => actual == &json!({"type": "null"}),
                _ => {
                    actual.as_object().is_some_and(|object| object.len() == 2)
                        && actual["type"].as_str() == Some("bool")
                        && actual["value"].as_bool().is_some()
                }
            };
            if !valid_payload {
                detected_violations.push(format!("event {} payload mismatch", index + 1));
            }
        }
        let integrity_passed = detected_violations.is_empty();
        json!({
            "case_id": CASE,
            "events": events,
            "violations": detected_violations,
            "integrity_passed": integrity_passed
        })
    }
}

/// Requested report output marks native panics without mutating recorded observations.
pub struct Guard {
    recorder: std::sync::Arc<Recorder>,
    requested_path: Option<std::path::PathBuf>,
}
impl Guard {
    pub fn new(
        recorder: std::sync::Arc<Recorder>,
        requested_path: Option<std::path::PathBuf>,
    ) -> Self {
        Self {
            recorder,
            requested_path,
        }
    }

    pub fn recorder(&self) -> std::sync::Arc<Recorder> {
        self.recorder.clone()
    }

    pub fn requested_path(&self) -> Option<&std::path::Path> {
        self.requested_path.as_deref()
    }
}
impl Drop for Guard {
    fn drop(&mut self) {
        let Some(path) = &self.requested_path else {
            return;
        };
        let panicking = std::thread::panicking();
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let mut report = self.recorder.report();
            report["native_thread_panicking"] = json!(panicking);
            if panicking {
                report["integrity_passed"] = json!(false);
            }
            let bytes = serde_json::to_vec(&report).map_err(|error| error.to_string())?;
            std::fs::write(path, bytes).map_err(|error| error.to_string())
        }));
        let error = match result {
            Ok(Ok(())) => return,
            Ok(Err(error)) => error,
            Err(_) => "trace snapshot/serialization/write panicked".into(),
        };
        if panicking {
            let _ = std::io::Write::write_all(
                &mut std::io::stderr().lock(),
                format!("wallet configure output integrity failure: {error}\n").as_bytes(),
            );
        } else {
            panic!("wallet configure output integrity failure: {error}");
        }
    }
}

pub fn instrument_builder(
    builder: laravel::foundation::ApplicationBuilder,
) -> laravel::Application {
    builder
        .with_services(|services| {
            services.singleton(|_| async { Ok(Recorder::new()) });
        })
        .create()
}

pub fn create_app() -> laravel::Application {
    instrument_builder(crate::support::app_builder())
}

impl Guard {
    pub async fn enter() -> Self {
        let recorder: std::sync::Arc<Recorder> =
            laravel::resolve::<Recorder>().await.unwrap().into();
        let requested_path = std::env::var_os("JWALLET_CONFIGURE_TRACE_PATH").map(Into::into);
        Self::new(recorder, requested_path)
    }
}
