// SOURCE PREPARATION ONLY: not registered, compiled or executed.
// These controls test our observation-service registration, not wallet behavior.
use crate::observer::{Guard, Recorder, checkpoint};
use serde_json::json;
use std::sync::Arc;

#[laravel::test(app = crate::observer::create_app)]
async fn case_and_guard_share_the_registered_actual_recorder(app: laravel::Application) {
    // The later capture launcher must exclude the output-path environment variable.
    assert!(std::env::var_os("JWALLET_CONFIGURE_TRACE_PATH").is_none());
    let case_recorder: Arc<Recorder> = app.resolve::<Recorder>().await.into();
    assert!(!checkpoint(&case_recorder, 1, false));
    assert_eq!(case_recorder.snapshot().as_array().unwrap().len(), 1);
    let guard = Guard::enter().await;
    let guard_recorder = guard.recorder();
    let resolved_again: Arc<Recorder> = app.resolve::<Recorder>().await.into();
    assert!(Arc::ptr_eq(&case_recorder, &guard_recorder));
    assert!(Arc::ptr_eq(&case_recorder, &resolved_again));
    assert_eq!(guard_recorder.snapshot(), case_recorder.snapshot());
    assert_eq!(guard.requested_path(), None);
}

#[laravel::test(app = crate::observer::create_app)]
async fn independent_hosts_keep_observation_buffers_separate(app: laravel::Application) {
    let first: Arc<Recorder> = app.resolve::<Recorder>().await.into();
    assert!(!checkpoint(&first, 1, false));
    let other_app = crate::observer::create_app();
    let second: Arc<Recorder> = other_app.resolve::<Recorder>().await.into();
    assert!(!Arc::ptr_eq(&first, &second));
    assert_eq!(first.snapshot().as_array().unwrap().len(), 1);
    assert_eq!(second.snapshot(), json!([]));
}
