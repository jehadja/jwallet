//! Infrastructure controls; none are original wallet cases or constructor counts.
use super::*;
use std::sync::atomic::{AtomicUsize, Ordering};

#[laravel::test(app = create_app)]
async fn compound_forwards_once_and_records_actual(_app: laravel::Application) {
    let recorder = Recorder::new();
    let calls = AtomicUsize::new(0);
    let actual = observe_get_table(&recorder, || async {
        calls.fetch_add(1, Ordering::SeqCst);
        "actual-owned-π".to_owned()
    })
    .await;
    assert_eq!(calls.load(Ordering::SeqCst), 1);
    assert_eq!(actual, "actual-owned-π");
    let trace = recorder.snapshot();
    assert_eq!(trace["events"].as_array().unwrap().len(), 2);
    assert_eq!(
        trace["events"][1]["actual"],
        json!({"type":"string","value":actual})
    );
}

#[laravel::test(app = create_app)]
async fn failed_native_assertion_keeps_actual(_app: laravel::Application) {
    let recorder = Recorder::new();
    let actual = observe_get_table(&recorder, || async { "different-actual".to_owned() }).await;
    let failed = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        crate::observer::observed_eq!(&*recorder, actual, "purchase");
    }));
    assert!(failed.is_err());
    let trace = recorder.snapshot();
    assert_eq!(trace["events"].as_array().unwrap().len(), 3);
    assert_eq!(
        trace["events"][2]["actual"],
        json!({"type":"string","value":"different-actual"})
    );
}

fn marker_factory_app() -> laravel::Application {
    instrument_builder(crate::support::app_builder().with_services(|services| {
        services.bind(async |_| {
            Ok(jwallet::models::Purchase::new(
                jwallet::config::WalletPurchaseConfig::new(Some(
                    "actual-factory-config-marker".into(),
                )),
            ))
        });
    }))
}

#[laravel::test(app = marker_factory_app)]
async fn actual_factory_selected_configuration_is_not_bypassed(_app: laravel::Application) {
    let recorder = Recorder::new();
    let actual = observe_get_table(&recorder, || async {
        laravel::resolve::<jwallet::models::Purchase>()
            .await
            .unwrap()
            .get_table()
    })
    .await;
    assert_eq!(actual, "actual-factory-config-marker");
    let failed = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        crate::observer::observed_eq!(&*recorder, actual, "purchase");
    }));
    assert!(failed.is_err());
    assert_eq!(
        recorder.snapshot()["events"][1]["actual"],
        json!({"type":"string","value":"actual-factory-config-marker"})
    );
}

#[derive(Debug)]
struct FactoryMarkerFailure;
impl std::fmt::Display for FactoryMarkerFailure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("actual purchase factory marker failure")
    }
}
impl std::error::Error for FactoryMarkerFailure {}
fn failed_factory_app() -> laravel::Application {
    instrument_builder(crate::support::app_builder().with_services(|services| {
        services.bind(async |_| {
            Err::<jwallet::models::Purchase, laravel::Error>(FactoryMarkerFailure.into())
        });
    }))
}

#[laravel::test(app = failed_factory_app)]
async fn real_factory_error_is_typed_before_original_unwrap(_app: laravel::Application) {
    let error = laravel::resolve::<jwallet::models::Purchase>()
        .await
        .err()
        .expect("real factory fails");
    assert!(error.downcast_ref::<FactoryMarkerFailure>().is_some());
    let recorder = laravel::resolve::<Recorder>().await.unwrap();
    assert!(recorder.snapshot()["events"].as_array().unwrap().is_empty());
}

#[laravel::test(app = failed_factory_app)]
async fn factory_unwrap_child(_app: laravel::Application) {
    if std::env::var("JWALLET_PURCHASE_CHILD").as_deref() != Ok("factory") {
        return;
    }
    let guard = Guard::enter().await;
    let recorder = guard.recorder();
    let actual = observe_get_table(&recorder, || async {
        laravel::resolve::<jwallet::models::Purchase>()
            .await
            .unwrap()
            .get_table()
    })
    .await;
    crate::observer::observed_eq!(&*recorder, actual, "purchase");
}

static NEXT_DIRECTORY: AtomicUsize = AtomicUsize::new(0);
const DIRECTORY_ATTEMPTS: usize = 64;

fn try_directory_at(
    base: &std::path::Path,
    pid: u32,
    stamp: u128,
    counter: &AtomicUsize,
    attempt_limit: usize,
) -> std::io::Result<std::path::PathBuf> {
    for _ in 0..attempt_limit {
        let sequence = counter
            .try_update(Ordering::Relaxed, Ordering::Relaxed, |n| n.checked_add(1))
            .map_err(|_| std::io::Error::other("purchase observer directory counter exhausted"))?;
        let path = base.join(format!(
            "jwallet-purchase-observer-{}-{}-{}",
            pid, stamp, sequence
        ));
        match std::fs::create_dir(&path) {
            Ok(()) => return Ok(path),
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(error),
        }
    }
    Err(std::io::Error::new(
        std::io::ErrorKind::AlreadyExists,
        "purchase observer directory collision attempt budget exhausted",
    ))
}

fn directory_at(base: &std::path::Path, pid: u32, stamp: u128) -> std::path::PathBuf {
    try_directory_at(base, pid, stamp, &NEXT_DIRECTORY, DIRECTORY_ATTEMPTS).unwrap()
}
fn directory() -> std::path::PathBuf {
    directory_at(
        &std::env::temp_dir(),
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos(),
    )
}
fn child(name: &str, mode: &str, path: Option<&std::path::Path>) -> std::process::Output {
    let mut command = std::process::Command::new(std::env::current_exe().unwrap());
    command
        .args(["--exact", name, "--nocapture"])
        .env("JWALLET_PURCHASE_CHILD", mode)
        .env_remove("JWALLET_PURCHASE_TRACE_PATH");
    if let Some(path) = path {
        command.env("JWALLET_PURCHASE_TRACE_PATH", path);
    }
    command.output().unwrap()
}

#[test]
fn actual_original_unwrap_failure_cannot_produce_passed_capture() {
    let dir = directory();
    let path = dir.join("trace.json");
    let result = child(
        "observer::controls::factory_unwrap_child",
        "factory",
        Some(&path),
    );
    assert_eq!(result.status.code(), Some(101));
    // Only the actual panic boundary is asserted here. Typed factory identity is
    // inspected separately before unwrap, never reconstructed from panic text.
    assert!(String::from_utf8_lossy(&result.stderr).contains("called `Result::unwrap()`"));
    if path.exists() {
        let trace: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        assert_ne!(trace["integrity_passed"], true);
    }
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn guard_child() {
    let Ok(mode) = std::env::var("JWALLET_PURCHASE_CHILD") else {
        return;
    };
    let recorder = Recorder::new();
    let _guard = Guard {
        recorder: recorder.clone(),
        path: std::env::var_os("JWALLET_PURCHASE_TRACE_PATH").map(Into::into),
    };
    if mode == "poison-panic" {
        let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let _locked = recorder.state.lock().unwrap();
            panic!("actual recorder poison");
        }));
    }
    if mode == "no-env-panic" || mode == "poison-panic" {
        panic!("original purchase panic retained");
    }
}

#[test]
fn ordinary_no_environment_stays_native_and_preserves_original_panic() {
    let normal = child("observer::controls::guard_child", "no-env-ok", None);
    assert!(normal.status.success());
    let panicking = child("observer::controls::guard_child", "no-env-panic", None);
    assert_eq!(panicking.status.code(), Some(101));
    assert!(
        String::from_utf8_lossy(&panicking.stderr).contains("original purchase panic retained")
    );
}

#[test]
fn requested_output_failure_and_poison_fail_closed_without_abort() {
    let dir = directory();
    let file = dir.join("actual-file");
    std::fs::write(&file, b"not a directory").unwrap();
    let failed = child(
        "observer::controls::guard_child",
        "write-fail",
        Some(&file.join("trace.json")),
    );
    assert_eq!(failed.status.code(), Some(101));
    assert!(String::from_utf8_lossy(&failed.stderr).contains("purchase output integrity failure"));
    let poison = child(
        "observer::controls::guard_child",
        "poison-panic",
        Some(&dir.join("poison.json")),
    );
    assert_eq!(poison.status.code(), Some(101));
    assert!(String::from_utf8_lossy(&poison.stderr).contains("original purchase panic retained"));
    assert!(!dir.join("poison.json").exists());
    std::fs::remove_dir_all(dir).unwrap();
}

// Independently owned parent: never calls the allocator under test or adopts a
// pre-existing entry. Setup failures are not allocator regression evidence.
struct AllocatorTestParent(std::path::PathBuf);
impl AllocatorTestParent {
    fn new(test_name: &str) -> Self {
        let path = std::env::temp_dir().join(format!(
            "jwallet-purchase-allocator-fixture-{test_name}-{}",
            std::process::id()
        ));
        std::fs::create_dir(&path).expect("exclusive allocator test parent setup");
        Self(path)
    }
}
impl Drop for AllocatorTestParent {
    fn drop(&mut self) {
        // Only a parent this test successfully created is ever cleaned up.
        if let Err(error) = std::fs::remove_dir_all(&self.0) {
            eprintln!("owned allocator test parent cleanup failed: {error}");
        }
    }
}

#[test]
fn temp_directory_fixed_inputs_first_allocation_ready() {
    let parent = AllocatorTestParent::new("first-allocation-ready");
    let pid = std::process::id();
    let path = directory_at(&parent.0, pid, 123456789);
    assert!(path.is_dir());
    assert_eq!(path.parent(), Some(parent.0.as_path()));
}

#[test]
fn temp_directory_same_tick_allocations_are_distinct() {
    let parent = AllocatorTestParent::new("same-tick-distinct");
    let pid = std::process::id();
    let first = directory_at(&parent.0, pid, 123456789);
    assert!(first.is_dir());
    let second = directory_at(&parent.0, pid, 123456789);
    assert_ne!(first, second);
    assert!(first.is_dir());
    assert!(second.is_dir());
}

// Additional allocator properties; local counters isolate collision/error edges
// without poisoning the process-wide allocator used by actual observer controls.
#[test]
fn temp_directory_fixed_tick_concurrent_allocations_are_distinct() {
    let parent = AllocatorTestParent::new("fixed-tick-concurrent");
    let pid = std::process::id();
    let barrier = std::sync::Barrier::new(9);
    let paths = std::thread::scope(|scope| {
        let handles: Vec<_> = (0..8)
            .map(|_| {
                scope.spawn(|| {
                    barrier.wait();
                    directory_at(&parent.0, pid, 123456789)
                })
            })
            .collect();
        barrier.wait();
        handles
            .into_iter()
            .map(|h| h.join().unwrap())
            .collect::<Vec<_>>()
    });
    assert_eq!(paths.len(), 8);
    assert_eq!(
        paths.iter().collect::<std::collections::HashSet<_>>().len(),
        8
    );
    assert!(
        paths
            .iter()
            .all(|p| p.is_dir() && p.parent() == Some(parent.0.as_path()))
    );
}

#[test]
fn temp_directory_stale_candidate_is_preserved_and_skipped() {
    let parent = AllocatorTestParent::new("stale-candidate");
    let pid = std::process::id();
    let stale = parent
        .0
        .join(format!("jwallet-purchase-observer-{pid}-123456789-0"));
    std::fs::create_dir(&stale).unwrap();
    std::fs::write(stale.join("sentinel"), b"preserve stale contents").unwrap();
    let counter = AtomicUsize::new(0);
    let fresh = try_directory_at(&parent.0, pid, 123456789, &counter, 3).unwrap();
    assert_ne!(fresh, stale);
    assert!(fresh.is_dir());
    assert_eq!(
        std::fs::read(stale.join("sentinel")).unwrap(),
        b"preserve stale contents"
    );
    assert_eq!(counter.load(Ordering::Relaxed), 2);
}

#[test]
fn temp_directory_non_collision_io_error_is_not_retried_or_relabelled() {
    let parent = AllocatorTestParent::new("non-collision-error");
    let blocking = parent.0.join("actual-file");
    std::fs::write(&blocking, b"real file blocks directory parent").unwrap();
    let direct = std::fs::create_dir(blocking.join("direct-io-reference")).unwrap_err();
    assert_ne!(direct.kind(), std::io::ErrorKind::AlreadyExists);
    let counter = AtomicUsize::new(0);
    let error =
        try_directory_at(&blocking, std::process::id(), 123456789, &counter, 4).unwrap_err();
    assert_eq!(error.kind(), direct.kind());
    assert_eq!(error.raw_os_error(), direct.raw_os_error());
    assert_eq!(counter.load(Ordering::Relaxed), 1);
    assert_eq!(
        std::fs::read(&blocking).unwrap(),
        b"real file blocks directory parent"
    );
}

#[test]
fn temp_directory_collision_attempt_budget_is_finite() {
    let parent = AllocatorTestParent::new("collision-budget");
    let pid = std::process::id();
    for index in 0..2 {
        let stale = parent
            .0
            .join(format!("jwallet-purchase-observer-{pid}-123456789-{index}"));
        std::fs::create_dir(&stale).unwrap();
        std::fs::write(stale.join("sentinel"), b"leave collision intact").unwrap();
    }
    let counter = AtomicUsize::new(0);
    let error = try_directory_at(&parent.0, pid, 123456789, &counter, 2).unwrap_err();
    assert_eq!(error.kind(), std::io::ErrorKind::AlreadyExists);
    assert_eq!(counter.load(Ordering::Relaxed), 2);
    assert!(
        !parent
            .0
            .join(format!("jwallet-purchase-observer-{pid}-123456789-2"))
            .exists()
    );
    for index in 0..2 {
        let sentinel = parent.0.join(format!(
            "jwallet-purchase-observer-{pid}-123456789-{index}/sentinel"
        ));
        assert_eq!(std::fs::read(sentinel).unwrap(), b"leave collision intact");
    }
}

#[test]
fn temp_directory_counter_exhaustion_never_wraps_or_poisons_global_counter() {
    let parent = AllocatorTestParent::new("counter-exhaustion");
    let pid = std::process::id();
    let counter = AtomicUsize::new(usize::MAX - 1);
    let last = try_directory_at(&parent.0, pid, 123456789, &counter, 2).unwrap();
    assert!(last.is_dir());
    let error = try_directory_at(&parent.0, pid, 123456789, &counter, 2).unwrap_err();
    assert_eq!(error.kind(), std::io::ErrorKind::Other);
    assert_eq!(
        error.to_string(),
        "purchase observer directory counter exhausted"
    );
    assert_eq!(counter.load(Ordering::Relaxed), usize::MAX);
    assert_eq!(std::fs::read_dir(&parent.0).unwrap().count(), 1);
}
