//! WalletConfigure observation controls and one source-derived original case.
#[path = "wallet_configure_observer.rs"]
mod observer;

#[allow(dead_code, unused_imports)]
#[path = "../../../tests/support/mod.rs"]
mod support;

#[cfg(test)]
mod checks {
    use super::observer::{Recorder, checkpoint, observe_call};
    use serde_json::json;
    use std::cell::Cell;

    #[test]
    fn bool_unit_callbacks_forward_once_and_checkpoint_forwards_false() {
        let recorder = Recorder::new();
        let bool_calls = Cell::new(0);
        let bool_token = String::from("consumed by the real FnOnce bool callback");
        let actual = observe_call(&recorder, 1, "isRunsMigrations", || {
            drop(bool_token);
            bool_calls.set(bool_calls.get() + 1);
            false
        });
        assert!(!actual);
        assert_eq!(bool_calls.get(), 1);
        assert!(!checkpoint(&recorder, 1, actual));

        let unit_calls = Cell::new(0);
        let unit_token = String::from("consumed by the real FnOnce unit callback");
        observe_call(&recorder, 2, "ignoreMigrations", || {
            drop(unit_token);
            unit_calls.set(unit_calls.get() + 1);
        });
        assert_eq!(unit_calls.get(), 1);
    }

    #[test]
    fn completed_callbacks_emit_actual_five_stage_prefix() {
        let recorder = Recorder::new();
        let getter_calls = Cell::new(0);
        let actual = observe_call(&recorder, 1, "isRunsMigrations", || {
            getter_calls.set(getter_calls.get() + 1);
            false
        });
        assert!(!actual);
        assert_eq!(getter_calls.get(), 1);
        assert!(!checkpoint(&recorder, 1, actual));
        let ignore_calls = Cell::new(0);
        observe_call(&recorder, 2, "ignoreMigrations", || {
            ignore_calls.set(ignore_calls.get() + 1);
        });
        assert_eq!(ignore_calls.get(), 1);
        let expected = json!([
            {
                "label": "Bavix\\Wallet\\Test\\Units\\Service\\WalletConfigureTest::test_ignore_migrations::interaction:1",
                "kind": "interaction",
                "actual": {"type": "object", "value": {
                    "source_type": {"type": "string", "value": "Bavix\\Wallet\\WalletConfigure"},
                    "method": {"type": "string", "value": "isRunsMigrations"},
                    "arguments": {"type": "array", "value": []}
                }}
            },
            {
                "label": "Bavix\\Wallet\\Test\\Units\\Service\\WalletConfigureTest::test_ignore_migrations::return:1",
                "kind": "return",
                "actual": {"type": "bool", "value": false}
            },
            {
                "label": "Bavix\\Wallet\\Test\\Units\\Service\\WalletConfigureTest::test_ignore_migrations::checkpoint:1",
                "kind": "assertion",
                "actual": {"type": "bool", "value": false}
            },
            {
                "label": "Bavix\\Wallet\\Test\\Units\\Service\\WalletConfigureTest::test_ignore_migrations::interaction:2",
                "kind": "interaction",
                "actual": {"type": "object", "value": {
                    "source_type": {"type": "string", "value": "Bavix\\Wallet\\WalletConfigure"},
                    "method": {"type": "string", "value": "ignoreMigrations"},
                    "arguments": {"type": "array", "value": []}
                }}
            },
            {
                "label": "Bavix\\Wallet\\Test\\Units\\Service\\WalletConfigureTest::test_ignore_migrations::return:2",
                "kind": "return",
                "actual": {"type": "null"}
            }
        ]);
        assert_eq!(recorder.snapshot(), expected);
    }

    #[test]
    fn panicking_callback_retains_payload_and_only_prior_interaction() {
        use std::panic::{AssertUnwindSafe, catch_unwind, panic_any};
        use std::sync::Arc;

        struct Sentinel;
        let recorder = Recorder::new();
        let calls = Cell::new(0);
        let retained = Arc::new(Sentinel);
        let panic_sentinel = retained.clone();
        let caught = catch_unwind(AssertUnwindSafe(|| {
            observe_call::<bool>(&recorder, 1, "isRunsMigrations", || {
                calls.set(calls.get() + 1);
                panic_any(panic_sentinel);
            })
        }));
        let payload = caught.expect_err("the actual callback must panic");
        let actual_sentinel = payload
            .downcast_ref::<Arc<Sentinel>>()
            .expect("the actual retained Arc sentinel payload must survive");
        assert!(Arc::ptr_eq(&retained, actual_sentinel));
        assert_eq!(calls.get(), 1);
        let expected = json!([
            {
                "label": "Bavix\\Wallet\\Test\\Units\\Service\\WalletConfigureTest::test_ignore_migrations::interaction:1",
                "kind": "interaction",
                "actual": {"type": "object", "value": {
                    "source_type": {"type": "string", "value": "Bavix\\Wallet\\WalletConfigure"},
                    "method": {"type": "string", "value": "isRunsMigrations"},
                    "arguments": {"type": "array", "value": []}
                }}
            }
        ]);
        assert_eq!(recorder.snapshot(), expected);
    }

    fn complete_local_sequence(
        first_method: &str,
        middle_call_ordinal: usize,
        bool_return_for_ignore: bool,
    ) -> Recorder {
        let recorder = Recorder::new();
        let state = Cell::new(true);
        let calls = Cell::new(0);
        let first = observe_call(&recorder, 1, first_method, || {
            calls.set(calls.get() + 1);
            state.get()
        });
        assert!(checkpoint(&recorder, 1, first));
        if bool_return_for_ignore {
            let actual = observe_call(&recorder, 2, "ignoreMigrations", || {
                calls.set(calls.get() + 1);
                state.set(false);
                false
            });
            assert!(!actual);
        } else {
            observe_call(&recorder, 2, "ignoreMigrations", || {
                calls.set(calls.get() + 1);
                state.set(false);
            });
        }
        let middle = observe_call(&recorder, middle_call_ordinal, "isRunsMigrations", || {
            calls.set(calls.get() + 1);
            state.get()
        });
        assert!(!checkpoint(&recorder, 2, middle));
        observe_call(&recorder, 4, "reset", || {
            calls.set(calls.get() + 1);
            state.set(true);
        });
        let last = observe_call(&recorder, 5, "isRunsMigrations", || {
            calls.set(calls.get() + 1);
            state.get()
        });
        assert!(checkpoint(&recorder, 3, last));
        assert_eq!(calls.get(), 5);
        assert!(state.get());
        assert_eq!(recorder.snapshot().as_array().unwrap().len(), 13);
        recorder
    }

    #[test]
    fn report_readiness_on_complete_local_sequence() {
        let recorder = complete_local_sequence("isRunsMigrations", 3, false);
        let report = recorder.report();
        assert_eq!(
            report["case_id"],
            "Bavix\\Wallet\\Test\\Units\\Service\\WalletConfigureTest::test_ignore_migrations"
        );
        assert_eq!(report["events"], recorder.snapshot());
        assert_eq!(report["events"].as_array().unwrap().len(), 13);
        assert_eq!(report["violations"], json!([]));
        assert_eq!(report["integrity_passed"], json!(true));
    }

    #[test]
    fn report_reject_empty_events() {
        let recorder = Recorder::new();
        assert_eq!(recorder.snapshot(), json!([]));
        let report = recorder.report();
        assert_eq!(report["events"], json!([]));
        assert_eq!(report["integrity_passed"], json!(false));
    }

    #[test]
    fn report_reject_partial_prefix() {
        let recorder = Recorder::new();
        let calls = Cell::new(0);
        let actual = observe_call(&recorder, 1, "isRunsMigrations", || {
            calls.set(calls.get() + 1);
            false
        });
        assert!(!actual);
        assert!(!checkpoint(&recorder, 1, actual));
        assert_eq!(calls.get(), 1);
        assert_eq!(recorder.snapshot().as_array().unwrap().len(), 3);
        let report = recorder.report();
        assert_eq!(report["events"], recorder.snapshot());
        assert_eq!(report["integrity_passed"], json!(false));
    }

    #[test]
    fn report_reject_wrong_source_method() {
        let recorder = complete_local_sequence("reset", 3, false);
        assert_eq!(
            recorder.snapshot()[0]["actual"]["value"]["method"],
            json!({"type": "string", "value": "reset"})
        );
        let report = recorder.report();
        assert_eq!(report["events"].as_array().unwrap().len(), 13);
        assert_eq!(report["integrity_passed"], json!(false));
    }

    #[test]
    fn report_reject_wrong_ordinal_with_thirteen_events() {
        let recorder = complete_local_sequence("isRunsMigrations", 4, false);
        assert_eq!(
            recorder.snapshot()[5]["label"],
            "Bavix\\Wallet\\Test\\Units\\Service\\WalletConfigureTest::test_ignore_migrations::interaction:4"
        );
        let report = recorder.report();
        assert_eq!(report["events"].as_array().unwrap().len(), 13);
        assert_eq!(report["integrity_passed"], json!(false));
    }

    #[test]
    fn report_reject_bool_return_for_declared_void_method() {
        let recorder = complete_local_sequence("isRunsMigrations", 3, true);
        assert_eq!(
            recorder.snapshot()[4]["actual"],
            json!({"type": "bool", "value": false})
        );
        let report = recorder.report();
        assert_eq!(report["events"].as_array().unwrap().len(), 13);
        assert_eq!(report["integrity_passed"], json!(false));
    }

    #[test]
    fn report_reject_extra_duplicate_checkpoint() {
        let recorder = complete_local_sequence("isRunsMigrations", 3, false);
        assert!(checkpoint(&recorder, 3, true));
        assert_eq!(recorder.snapshot().as_array().unwrap().len(), 14);
        let report = recorder.report();
        assert_eq!(report["events"].as_array().unwrap().len(), 14);
        assert_eq!(report["integrity_passed"], json!(false));
    }

    use super::observer::Guard;

    struct OwnedOutputDir {
        path: std::path::PathBuf,
    }
    impl OwnedOutputDir {
        fn new() -> Self {
            static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
            for _ in 0..128 {
                let ordinal = NEXT
                    .try_update(
                        std::sync::atomic::Ordering::SeqCst,
                        std::sync::atomic::Ordering::SeqCst,
                        |value| value.checked_add(1),
                    )
                    .expect("output temp candidate counter exhausted");
                let path = std::env::temp_dir().join(format!(
                    "jwallet-configure-output-{}-{ordinal}",
                    std::process::id()
                ));
                match std::fs::create_dir(&path) {
                    Ok(()) => return Self { path },
                    Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
                    Err(error) => panic!("exclusive output directory creation failed: {error}"),
                }
            }
            panic!("bounded exclusive output directory candidates exhausted");
        }
    }
    impl Drop for OwnedOutputDir {
        fn drop(&mut self) {
            // This path was created exclusively by this instance, never adopted.
            let _ = std::fs::remove_dir_all(&self.path);
        }
    }

    fn read_requested_output(path: &std::path::Path) -> serde_json::Value {
        let bytes = std::fs::read(path).expect("actual requested Guard report must exist");
        serde_json::from_slice(&bytes).expect("actual requested Guard report must be JSON")
    }

    #[test]
    fn output_readiness_no_requested_path() {
        let recorder = std::sync::Arc::new(complete_local_sequence("isRunsMigrations", 3, false));
        let before = recorder.report();
        let guard = Guard::new(recorder.clone(), None);
        assert!(std::sync::Arc::ptr_eq(&recorder, &guard.recorder()));
        assert_eq!(guard.requested_path(), None);
        drop(guard);
        assert_eq!(recorder.report(), before);
    }

    #[test]
    fn output_readiness_alternate_boolean_values_remain_structurally_valid() {
        let recorder = Recorder::new();
        let state = Cell::new(false);
        let calls = Cell::new(0);
        let first = observe_call(&recorder, 1, "isRunsMigrations", || {
            calls.set(calls.get() + 1);
            state.get()
        });
        assert!(!checkpoint(&recorder, 1, first));
        observe_call(&recorder, 2, "ignoreMigrations", || {
            calls.set(calls.get() + 1);
            state.set(true);
        });
        let middle = observe_call(&recorder, 3, "isRunsMigrations", || {
            calls.set(calls.get() + 1);
            state.get()
        });
        assert!(checkpoint(&recorder, 2, middle));
        observe_call(&recorder, 4, "reset", || {
            calls.set(calls.get() + 1);
            state.set(false);
        });
        let last = observe_call(&recorder, 5, "isRunsMigrations", || {
            calls.set(calls.get() + 1);
            state.get()
        });
        assert!(!checkpoint(&recorder, 3, last));
        assert_eq!(calls.get(), 5);
        let report = recorder.report();
        assert_eq!(report["events"].as_array().unwrap().len(), 13);
        assert_eq!(
            report["events"][1]["actual"],
            json!({"type": "bool", "value": false})
        );
        assert_eq!(
            report["events"][6]["actual"],
            json!({"type": "bool", "value": true})
        );
        assert_eq!(
            report["events"][11]["actual"],
            json!({"type": "bool", "value": false})
        );
        assert_eq!(report["violations"], json!([]));
        assert_eq!(report["integrity_passed"], json!(true));
    }

    #[test]
    fn output_writes_complete_actual_report() {
        let owner = OwnedOutputDir::new();
        let path = owner.path.join("trace.json");
        assert!(!path.exists());
        let recorder = std::sync::Arc::new(complete_local_sequence("isRunsMigrations", 3, false));
        let mut expected = recorder.report();
        assert_eq!(expected["integrity_passed"], json!(true));
        let guard = Guard::new(recorder.clone(), Some(path.clone()));
        assert!(std::sync::Arc::ptr_eq(&recorder, &guard.recorder()));
        assert_eq!(guard.requested_path(), Some(path.as_path()));
        drop(guard);
        let emitted = read_requested_output(&path);
        expected["native_thread_panicking"] = json!(false);
        assert_eq!(emitted, expected);
    }

    #[test]
    fn output_writes_partial_report_while_preserving_panic_payload() {
        use std::panic::{AssertUnwindSafe, catch_unwind, panic_any};
        use std::sync::Arc;
        struct Sentinel;
        let owner = OwnedOutputDir::new();
        let path = owner.path.join("trace.json");
        assert!(!path.exists());
        let recorder = Arc::new(Recorder::new());
        let retained = Arc::new(Sentinel);
        let actual_payload = retained.clone();
        let calls = Cell::new(0);
        let caught = catch_unwind(AssertUnwindSafe(|| {
            let guard = Guard::new(recorder.clone(), Some(path.clone()));
            observe_call::<bool>(&guard.recorder(), 1, "isRunsMigrations", || {
                calls.set(calls.get() + 1);
                panic_any(actual_payload);
            })
        }));
        let payload = caught.expect_err("the actual callback must panic");
        let actual_payload = payload
            .downcast_ref::<Arc<Sentinel>>()
            .expect("actual Arc sentinel");
        assert!(Arc::ptr_eq(&retained, actual_payload));
        assert_eq!(calls.get(), 1);
        assert_eq!(recorder.snapshot().as_array().unwrap().len(), 1);
        let mut expected = recorder.report();
        assert_eq!(expected["integrity_passed"], json!(false));
        let emitted = read_requested_output(&path);
        expected["native_thread_panicking"] = json!(true);
        assert_eq!(emitted, expected);
    }

    #[test]
    fn output_writes_invalid_report_on_panic_after_complete_trace() {
        use std::panic::{AssertUnwindSafe, catch_unwind, panic_any};
        use std::sync::Arc;
        struct Sentinel;
        let owner = OwnedOutputDir::new();
        let path = owner.path.join("trace.json");
        assert!(!path.exists());
        let recorder = Arc::new(complete_local_sequence("isRunsMigrations", 3, false));
        let mut expected = recorder.report();
        assert_eq!(expected["integrity_passed"], json!(true));
        let retained = Arc::new(Sentinel);
        let actual_payload = retained.clone();
        let caught = catch_unwind(AssertUnwindSafe(|| {
            let _guard = Guard::new(recorder.clone(), Some(path.clone()));
            panic_any(actual_payload);
        }));
        let payload = caught.expect_err("the actual completed-body panic must survive");
        let actual_payload = payload
            .downcast_ref::<Arc<Sentinel>>()
            .expect("actual Arc sentinel");
        assert!(Arc::ptr_eq(&retained, actual_payload));
        assert_eq!(recorder.report(), expected);
        let emitted = read_requested_output(&path);
        expected["native_thread_panicking"] = json!(true);
        expected["integrity_passed"] = json!(false);
        assert_eq!(emitted, expected);
    }

    #[test]
    fn output_reject_requested_write_failure() {
        use std::panic::{AssertUnwindSafe, catch_unwind};
        let owner = OwnedOutputDir::new();
        assert!(owner.path.is_dir());
        let recorder = std::sync::Arc::new(complete_local_sequence("isRunsMigrations", 3, false));
        assert_eq!(recorder.report()["integrity_passed"], json!(true));
        let attempted = catch_unwind(AssertUnwindSafe(|| {
            let guard = Guard::new(recorder, Some(owner.path.clone()));
            assert_eq!(guard.requested_path(), Some(owner.path.as_path()));
            drop(guard);
        }));
        assert!(
            attempted.is_err(),
            "ordinary requested-output failure must reject native success"
        );
    }

    #[test]
    fn output_child_unwind_payload() {
        use std::panic::{AssertUnwindSafe, catch_unwind, panic_any};
        use std::sync::Arc;
        struct Sentinel;
        let owner = OwnedOutputDir::new();
        assert!(owner.path.is_dir());
        let recorder = Arc::new(Recorder::new());
        let retained = Arc::new(Sentinel);
        let actual_payload = retained.clone();
        let calls = Cell::new(0);
        let caught = catch_unwind(AssertUnwindSafe(|| {
            let guard = Guard::new(recorder.clone(), Some(owner.path.clone()));
            observe_call::<bool>(&guard.recorder(), 1, "isRunsMigrations", || {
                calls.set(calls.get() + 1);
                panic_any(actual_payload);
            })
        }));
        let payload = caught.expect_err("the original unwind must survive failed output");
        let actual_payload = payload
            .downcast_ref::<Arc<Sentinel>>()
            .expect("actual Arc sentinel");
        let same_arc = Arc::ptr_eq(&retained, actual_payload);
        assert!(same_arc);
        assert_eq!(calls.get(), 1);
        assert_eq!(recorder.snapshot().as_array().unwrap().len(), 1);
        eprintln!(
            "JWALLET_CONFIGURE_UNWIND_READY {}",
            json!({
                "same_arc": same_arc, "callbacks": calls.get(),
                "events": recorder.snapshot().as_array().unwrap().len()
            })
        );
    }

    #[test]
    fn output_reject_missing_diagnostic_during_existing_unwind() {
        use sha2::{Digest, Sha256};
        let digest_hex = |bytes: &[u8]| {
            bytes
                .iter()
                .map(|byte| format!("{byte:02x}"))
                .collect::<String>()
        };
        let executable = std::env::current_exe().expect("actual observer test executable");
        let before_sha = digest_hex(Sha256::digest(std::fs::read(&executable).unwrap()).as_slice());
        let child_id = "checks::output_child_unwind_payload";
        let argv = vec![
            executable
                .to_str()
                .expect("native executable path UTF8")
                .to_owned(),
            "--exact".to_owned(),
            child_id.to_owned(),
            "--nocapture".to_owned(),
        ];
        let child = std::process::Command::new(&executable)
            .args(&argv[1..])
            .output()
            .expect("actual isolated unwind child must execute");
        let after_sha = digest_hex(Sha256::digest(std::fs::read(&executable).unwrap()).as_slice());
        let stdout_sha = digest_hex(Sha256::digest(&child.stdout).as_slice());
        let stderr_sha = digest_hex(Sha256::digest(&child.stderr).as_slice());
        let stdout = String::from_utf8(child.stdout).expect("actual child stdout UTF8");
        let stderr = String::from_utf8(child.stderr).expect("actual child stderr UTF8");
        eprintln!(
            "JWALLET_CONFIGURE_CHILD_CAPTURE {}",
            json!({
                "argv": argv, "current_exe": executable.to_str().unwrap(),
                "executable_sha256_before": before_sha,
                "executable_sha256_after": after_sha,
                "exit_code": child.status.code(), "stdout": stdout, "stderr": stderr,
                "stdout_sha256": stdout_sha, "stderr_sha256": stderr_sha
            })
        );
        assert_eq!(before_sha, after_sha);
        assert!(
            child.status.success(),
            "actual isolated unwind child must pass"
        );
        let lines: Vec<_> = stdout
            .lines()
            .filter(|line| line.starts_with("test "))
            .collect();
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0], format!("test {child_id} ... ok"));
        let tail = lines[1]
            .strip_prefix("test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; ")
            .expect("actual child must have one passing ordinary result");
        let (filtered, elapsed) = tail.split_once(" filtered out; finished in ").unwrap();
        filtered
            .parse::<usize>()
            .expect("actual child filtered count");
        assert!(elapsed.ends_with('s'));
        let ready_prefix = "JWALLET_CONFIGURE_UNWIND_READY ";
        let ready: Vec<_> = stderr
            .lines()
            .filter_map(|line| line.strip_prefix(ready_prefix))
            .collect();
        assert_eq!(ready.len(), 1);
        let actual_ready: serde_json::Value = serde_json::from_str(ready[0]).unwrap();
        assert_eq!(
            actual_ready,
            json!({"same_arc": true, "callbacks": 1, "events": 1})
        );
        assert!(
            stderr.contains("wallet configure output integrity failure:"),
            "existing unwind must retain an actual tooling diagnostic; child stderr: {stderr:?}"
        );
    }
}

#[path = "wallet_configure_host_checks.rs"]
mod host_checks;

#[path = "wallet_configure_original.rs"]
mod originals;
