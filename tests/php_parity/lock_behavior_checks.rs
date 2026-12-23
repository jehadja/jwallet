//! Lock ownership and cache-backend behavior through the real application.
use jwallet::{Error, lock::LockService};
use laravel::time::ToSpan;
use std::sync::{
    Arc,
    atomic::{AtomicBool, AtomicUsize, Ordering},
};
use tokio::sync::Notify;

#[laravel::test(app = crate::support::create_app)]
async fn nested_owner_preserves_errors_and_releases_the_backend(_app: laravel::Application) {
    let lock = laravel::resolve::<LockService>().await.unwrap();
    let cache = laravel::cache::store("memory").unwrap();
    let error = Error::runtime("actual callback error");
    let result = lock
        .block("nested", async || {
            assert!(lock.is_blocked("nested"));
            assert!(
                cache
                    .lock("wallet_lock::nested", 2.seconds())
                    .is_locked()
                    .await
                    .unwrap()
            );
            lock.block("nested", async || Err::<(), _>(error.clone()))
                .await
        })
        .await;
    assert!(result.unwrap_err().same_instance(&error));
    assert!(!lock.is_blocked("nested"));
    assert!(
        !cache
            .lock("wallet_lock::nested", 2.seconds())
            .is_locked()
            .await
            .unwrap()
    );
}

#[laravel::test(app = crate::support::create_app)]
async fn separately_spawned_tasks_wait_for_the_actual_backend_lock(_app: laravel::Application) {
    let lock: Arc<LockService> = laravel::resolve::<LockService>().await.unwrap().into();
    let entered = Arc::new(Notify::new());
    let release = Arc::new(Notify::new());
    let called_second = Arc::new(Notify::new());
    let active = Arc::new(AtomicUsize::new(0));
    let maximum = Arc::new(AtomicUsize::new(0));
    let first = {
        let (lock, entered, release, active, maximum) = (
            lock.clone(),
            entered.clone(),
            release.clone(),
            active.clone(),
            maximum.clone(),
        );
        laravel::task::spawn(async move {
            lock.block("concurrent", async || {
                maximum.fetch_max(active.fetch_add(1, Ordering::SeqCst) + 1, Ordering::SeqCst);
                entered.notify_one();
                release.notified().await;
                active.fetch_sub(1, Ordering::SeqCst);
                Ok(())
            })
            .await
        })
    };
    entered.notified().await;
    let second = {
        let (lock, called, active, maximum) = (
            lock.clone(),
            called_second.clone(),
            active.clone(),
            maximum.clone(),
        );
        laravel::task::spawn(async move {
            let independently_blocked = lock.is_blocked("concurrent");
            let result = lock
                .block("concurrent", async || {
                    maximum.fetch_max(active.fetch_add(1, Ordering::SeqCst) + 1, Ordering::SeqCst);
                    called.notify_one();
                    active.fetch_sub(1, Ordering::SeqCst);
                    Ok(())
                })
                .await;
            (independently_blocked, result)
        })
    };
    let entered_while_first_held =
        laravel::task::timeout(100.milliseconds(), called_second.notified())
            .await
            .is_ok();
    release.notify_one();
    first.await.unwrap().unwrap();
    let (independently_blocked, result) = second.await.unwrap();
    result.unwrap();
    assert!(!independently_blocked);
    assert!(!entered_while_first_held);
    assert_eq!(maximum.load(Ordering::SeqCst), 1);
}

#[laravel::test(app = crate::support::create_app)]
async fn transaction_locks_remain_until_the_owning_task_releases(_app: laravel::Application) {
    let lock: Arc<LockService> = laravel::resolve::<LockService>().await.unwrap().into();
    let mut transaction = laravel::db::begin().await.unwrap();
    let mut inside = false;
    transaction
        .scope(async |_| {
            inside = lock
                .block("transaction", async || Ok(lock.is_blocked("transaction")))
                .await
                .unwrap();
            Ok(())
        })
        .await
        .unwrap();
    transaction.commit().await.unwrap();
    let after_commit = lock.is_blocked("transaction");
    let other = lock.clone();
    laravel::task::spawn(async move { other.releases(&["transaction"]).await })
        .await
        .unwrap()
        .unwrap();
    let after_foreign_release = lock.is_blocked("transaction");
    let backend_held = laravel::cache::store("memory")
        .unwrap()
        .lock("wallet_lock::transaction", 2.seconds())
        .is_locked()
        .await
        .unwrap();
    lock.releases(&["transaction"]).await.unwrap();
    assert!(inside);
    assert!(after_commit);
    assert!(after_foreign_release);
    assert!(backend_held);
    assert!(!lock.is_blocked("transaction"));
    assert!(
        !laravel::cache::store("memory")
            .unwrap()
            .lock("wallet_lock::transaction", 2.seconds())
            .is_locked()
            .await
            .unwrap()
    );
}

#[laravel::test(app = crate::support::create_app)]
async fn cancelled_callback_releases_its_actual_backend_lock(_app: laravel::Application) {
    let lock: Arc<LockService> = laravel::resolve::<LockService>().await.unwrap().into();
    let entered = Arc::new(Notify::new());
    let backend_was_held = Arc::new(AtomicBool::new(false));
    let handle = {
        let (lock, entered, held) = (lock.clone(), entered.clone(), backend_was_held.clone());
        laravel::task::spawn(async move {
            lock.block("cancelled", async || {
                let backend = laravel::cache::store("memory")
                    .unwrap()
                    .lock("wallet_lock::cancelled", 2.seconds());
                held.store(backend.is_locked().await.unwrap(), Ordering::SeqCst);
                entered.notify_one();
                std::future::pending::<()>().await;
                Ok(())
            })
            .await
        })
    };
    entered.notified().await;
    handle.abort();
    assert!(handle.await.unwrap_err().is_cancelled());
    let backend = laravel::cache::store("memory")
        .unwrap()
        .lock("wallet_lock::cancelled", 2.seconds());
    backend
        .block(1.seconds())
        .get(|| async { Ok(()) })
        .await
        .unwrap();
    assert!(backend_was_held.load(Ordering::SeqCst));
    assert!(!backend.is_locked().await.unwrap());
}
