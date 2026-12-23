//! Native lazy-fork contracts derived from StateService and AtomicService.
use jwallet::{Error, balance_state::StateService};
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};
#[tokio::test]
async fn first_read_loads_the_entire_group_once_without_rounding() {
    let state = StateService::new();
    let calls = Arc::new(AtomicUsize::new(0));
    let observed = calls.clone();
    let _scope = state.fork(vec!["a".into(), "b".into()], move || async move {
        observed.fetch_add(1, Ordering::SeqCst);
        Ok(vec![
            ("a".into(), "1.50".into()),
            ("b".into(), "2.250".into()),
        ])
    });
    assert_eq!(calls.load(Ordering::SeqCst), 0);
    assert_eq!(state.get("a").await.unwrap(), Some("1.50".into()));
    assert_eq!(state.get("b").await.unwrap(), Some("2.250".into()));
    assert_eq!(calls.load(Ordering::SeqCst), 1);
}
#[tokio::test]
async fn callback_is_consumed_before_recursive_reads_and_missing_results_are_none() {
    let state = Arc::new(StateService::new());
    let inner = state.clone();
    let _scope = state.fork(vec!["a".into(), "b".into()], move || async move {
        assert_eq!(inner.get("a").await?, None);
        assert_eq!(inner.get("b").await?, None);
        Ok(vec![("a".into(), "7".into()), ("extra".into(), "9".into())])
    });
    assert_eq!(state.get("a").await.unwrap(), Some("7".into()));
    assert_eq!(state.get("b").await.unwrap(), None);
    assert_eq!(state.get("extra").await.unwrap(), Some("9".into()));
}
#[tokio::test]
async fn dropping_a_pending_key_cancels_its_whole_lazy_callback() {
    let state = StateService::new();
    let calls = Arc::new(AtomicUsize::new(0));
    let observed = calls.clone();
    let _scope = state.fork(vec!["a".into(), "b".into()], move || async move {
        observed.fetch_add(1, Ordering::SeqCst);
        Ok(vec![("b".into(), "3".into())])
    });
    state.drop_key("a");
    assert_eq!(state.get("b").await.unwrap(), None);
    assert_eq!(calls.load(Ordering::SeqCst), 0);
}
#[tokio::test]
async fn dropping_a_loaded_key_keeps_its_loaded_sibling() {
    let state = StateService::new();
    let _scope = state.fork(vec!["a".into(), "b".into()], || async {
        Ok(vec![("a".into(), "1".into()), ("b".into(), "2".into())])
    });
    assert_eq!(state.get("a").await.unwrap(), Some("1".into()));
    state.drop_key("a");
    assert_eq!(state.get("a").await.unwrap(), None);
    assert_eq!(state.get("b").await.unwrap(), Some("2".into()));
}
#[tokio::test]
async fn callback_error_keeps_identity_and_is_not_retried() {
    let state = StateService::new();
    let expected = Error::runtime("fork failed");
    let thrown = expected.clone();
    let _scope = state.fork(
        vec!["a".into(), "b".into()],
        move || async move { Err(thrown) },
    );
    assert!(state.get("a").await.unwrap_err().same_instance(&expected));
    assert_eq!(state.get("b").await.unwrap(), None);
}
#[tokio::test]
async fn guard_cleanup_preserves_a_newer_fork_and_tasks_have_separate_overlays() {
    let state = Arc::new(StateService::new());
    let old = state.fork(vec!["a".into()], || async {
        Ok(vec![("a".into(), "old".into())])
    });
    let current = state.fork(vec!["a".into()], || async {
        Ok(vec![("a".into(), "current".into())])
    });
    drop(old);
    let child = state.clone();
    tokio::spawn(async move {
        assert_eq!(child.get("a").await.unwrap(), None);
        let _scope = child.fork(vec!["a".into()], || async {
            Ok(vec![("a".into(), "child".into())])
        });
        assert_eq!(child.get("a").await.unwrap(), Some("child".into()));
    })
    .await
    .unwrap();
    assert_eq!(state.get("a").await.unwrap(), Some("current".into()));
    drop(current);
    assert_eq!(state.get("a").await.unwrap(), None);
}
#[tokio::test]
async fn cancelling_a_running_loader_consumes_it_and_the_scope_can_be_replaced() {
    let state = StateService::new();
    let (started, ready) = tokio::sync::oneshot::channel();
    let scope = state.fork(vec!["a".into(), "b".into()], move || async move {
        let _ = started.send(());
        std::future::pending().await
    });
    let mut loading = Box::pin(state.get("a"));
    tokio::select! {_=&mut loading=>panic!("pending loader unexpectedly completed"),_=ready=>()}
    drop(loading);
    assert_eq!(state.get("b").await.unwrap(), None);
    drop(scope);
    let _next = state.fork(vec!["a".into()], || async {
        Ok(vec![("a".into(), "7".into())])
    });
    assert_eq!(state.get("a").await.unwrap(), Some("7".into()));
}
