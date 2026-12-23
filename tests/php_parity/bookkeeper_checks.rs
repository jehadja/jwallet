//! Bookkeeper and batched storage against real SQL records and framework cache.
use crate::support::users::UserFactory;
use jwallet::{
    ErrorKind, ErrorOrigin,
    bookkeeper::BookkeeperService,
    lock::LockService,
    math::MathOperations,
    storage::{StorageOperations, StorageService},
};
use std::{sync::Arc, time::Duration};

async fn services() -> (Arc<StorageService>, BookkeeperService) {
    let storage = Arc::new(StorageService::new(
        laravel::resolve::<dyn MathOperations>()
            .await
            .unwrap()
            .into(),
        laravel::cache::store("memory").unwrap(),
        Duration::from_secs(86_400),
    ));
    let operations: Arc<dyn StorageOperations> = storage.clone();
    let bookkeeper = BookkeeperService::new(
        operations,
        laravel::resolve::<LockService>().await.unwrap().into(),
    );
    (storage, bookkeeper)
}

#[laravel::test(app = crate::support::create_app)]
async fn missing_batches_report_every_key_before_any_increase_write(_app: laravel::Application) {
    let (storage, _) = services().await;
    storage
        .multi_sync(vec![
            ("present".into(), 10.into()),
            ("other".into(), 20.into()),
        ])
        .await
        .unwrap();
    let missing = storage
        .multi_get(&["missing-b".into(), "present".into(), "missing-a".into()])
        .await
        .unwrap_err();
    assert_eq!(missing.kind(), ErrorKind::RecordNotFound);
    assert_eq!(missing.origin(), ErrorOrigin::Package);
    assert_eq!(missing.code(), "512");
    assert_eq!(
        missing.missing_keys(),
        Some(["missing-b".to_owned(), "missing-a".to_owned()].as_slice())
    );
    assert!(missing.same_instance(&missing.clone()));
    let failure = storage
        .multi_increase(vec![
            ("present".into(), 1.into()),
            ("absent".into(), 2.into()),
        ])
        .await
        .unwrap_err();
    assert_eq!(
        failure.missing_keys(),
        Some(["absent".to_owned()].as_slice())
    );
    assert_eq!(storage.get("present").await.unwrap(), "10");
    let invalid = storage
        .multi_increase(vec![
            ("present".into(), 1.into()),
            ("other".into(), "invalid".into()),
        ])
        .await
        .unwrap_err();
    assert_eq!(invalid.kind(), ErrorKind::NumberFormat);
    assert_eq!(storage.get("present").await.unwrap(), "10");
    assert_eq!(storage.get("other").await.unwrap(), "20");
    let single = storage.get("absent").await.unwrap_err();
    assert_eq!(
        single.missing_keys(),
        Some(["absent".to_owned()].as_slice())
    );
}

#[laravel::test(app = crate::support::create_app)]
async fn batches_preserve_exact_rounding_order_and_forget_only_selected_key(
    _app: laravel::Application,
) {
    let (storage, _) = services().await;
    storage
        .multi_sync(vec![
            ("positive".into(), 1.into()),
            (
                "huge".into(),
                "99999999999999999999999999999999999999".into(),
            ),
        ])
        .await
        .unwrap();
    let operations: Arc<dyn StorageOperations> = storage.clone();
    assert_eq!(
        operations
            .multi_increase(vec![
                ("positive".into(), "-0.5".into()),
                ("huge".into(), "0.5".into())
            ])
            .await
            .unwrap(),
        vec![
            ("positive".into(), "1".into()),
            (
                "huge".into(),
                "100000000000000000000000000000000000000".into()
            )
        ]
    );
    assert_eq!(
        operations
            .multi_get(&["huge".into(), "positive".into()])
            .await
            .unwrap(),
        vec![
            (
                "huge".into(),
                "100000000000000000000000000000000000000".into()
            ),
            ("positive".into(), "1".into())
        ]
    );
    assert!(operations.forget("positive").await.unwrap());
    assert!(!operations.forget("positive").await.unwrap());
    assert_eq!(
        storage.get("huge").await.unwrap(),
        "100000000000000000000000000000000000000"
    );
}

#[laravel::test(app = crate::support::create_app)]
async fn cold_cache_seeds_only_missing_wallets_from_original_sql_balances(
    _app: laravel::Application,
) {
    let first = UserFactory::create().await.unwrap();
    let second = UserFactory::create().await.unwrap();
    first.deposit(37).await.unwrap();
    second.deposit(12).await.unwrap();
    let first = first.wallet().await.unwrap();
    let second = second.wallet().await.unwrap();
    let (storage, bookkeeper) = services().await;
    storage.sync(&first.uuid(), 999).await.unwrap();
    second.record_state().unwrap().set_attribute(
        "balance",
        jwallet::records::AttributeValue::Text("800".into()),
    );
    let values = bookkeeper
        .multi_amount(vec![
            (first.uuid(), first.clone()),
            (second.uuid(), second.clone()),
        ])
        .await
        .unwrap();
    assert_eq!(
        values,
        vec![(first.uuid(), "999".into()), (second.uuid(), "12".into())]
    );
    assert!(bookkeeper.forget(&second).await.unwrap());
    assert_eq!(bookkeeper.amount(&second).await.unwrap(), "12");
    assert_eq!(bookkeeper.amount(&first).await.unwrap(), "999");
    let tables = laravel::resolve::<jwallet::config::WalletTables>()
        .await
        .unwrap();
    assert_eq!(
        laravel::db::table(tables.physical(&tables.wallet))
            .filter(laravel::db::col("balance").eq("37"))
            .count()
            .await
            .unwrap(),
        1
    );
    assert_eq!(
        laravel::db::table(tables.physical(&tables.wallet))
            .filter(laravel::db::col("balance").eq("12"))
            .count()
            .await
            .unwrap(),
        1
    );
}

#[laravel::test(app = crate::support::create_app)]
async fn cold_increases_keep_nonmissing_cache_and_raw_fractional_deltas(
    _app: laravel::Application,
) {
    let first = UserFactory::create().await.unwrap();
    let second = UserFactory::create().await.unwrap();
    first.deposit(1).await.unwrap();
    second.deposit(20).await.unwrap();
    let first = first.wallet().await.unwrap();
    let second = second.wallet().await.unwrap();
    let (storage, bookkeeper) = services().await;
    assert_eq!(bookkeeper.increase(&first, "-0.5").await.unwrap(), "1");
    storage.sync(&first.uuid(), 100).await.unwrap();
    assert_eq!(
        bookkeeper
            .multi_increase(
                vec![
                    (first.uuid(), first.clone()),
                    (second.uuid(), second.clone())
                ],
                vec![(first.uuid(), "0.5".into()), (second.uuid(), "-0.5".into())]
            )
            .await
            .unwrap(),
        vec![(first.uuid(), "101".into()), (second.uuid(), "20".into())]
    );
    assert!(bookkeeper.forget(&first).await.unwrap());
    assert_eq!(bookkeeper.amount(&first).await.unwrap(), "1");
    assert!(bookkeeper.sync(&first, "41.5").await.unwrap());
    assert_eq!(bookkeeper.amount(&first).await.unwrap(), "42");
    assert_eq!(second.balance().await.unwrap(), "20");
}

#[laravel::test(app = crate::support::create_app)]
async fn batch_locks_do_not_hold_a_higher_key_while_waiting_for_a_lower_key(
    _app: laravel::Application,
) {
    use laravel::time::ToSpan;
    let first = UserFactory::create().await.unwrap();
    let second = UserFactory::create().await.unwrap();
    first.deposit(11).await.unwrap();
    second.deposit(22).await.unwrap();
    let mut wallets = vec![
        (first.wallet().await.unwrap(), "11".to_owned()),
        (second.wallet().await.unwrap(), "22".to_owned()),
    ];
    wallets.sort_by_key(|(wallet, _)| wallet.uuid());
    let (storage, bookkeeper) = services().await;
    for (wallet, _) in &wallets {
        storage.forget(&wallet.uuid()).await.unwrap();
    }
    let cache = laravel::cache::store("memory").unwrap();
    let lower = cache.lock(
        &format!("wallet_lock::{}", wallets[0].0.uuid()),
        2.seconds(),
    );
    let higher = cache.lock(
        &format!("wallet_lock::{}", wallets[1].0.uuid()),
        2.seconds(),
    );
    assert!(lower.acquire().await.unwrap());
    let reversed: Vec<_> = wallets
        .iter()
        .rev()
        .map(|(wallet, _)| (wallet.uuid(), wallet.clone()))
        .collect();
    let expected: Vec<_> = wallets
        .iter()
        .rev()
        .map(|(wallet, value)| (wallet.uuid(), value.clone()))
        .collect();
    let handle = laravel::task::spawn(async move { bookkeeper.multi_amount(reversed).await });
    let higher_held_while_lower_unavailable = laravel::task::timeout(75.milliseconds(), async {
        loop {
            if higher.is_locked().await.unwrap() {
                break;
            }
            laravel::task::sleep(1.milliseconds()).await;
        }
    })
    .await
    .is_ok();
    lower.release().await.unwrap();
    let result = handle.await.unwrap().unwrap();
    assert!(
        !higher_held_while_lower_unavailable,
        "all batches must acquire keys in the same order to avoid ABBA waits"
    );
    assert_eq!(result, expected, "lock order must not change result order");
}

#[laravel::test(app = crate::support::create_app)]
async fn evicted_balance_cannot_reuse_a_stale_instance_for_a_new_deposit(
    _app: laravel::Application,
) {
    let owner = UserFactory::create().await.unwrap();
    owner.deposit(37).await.unwrap();
    let current = owner.wallet().await.unwrap();
    let stale = jwallet::persistence::find_wallet_by_id(current.key().as_ref())
        .await
        .unwrap()
        .unwrap();
    current.deposit(5, None, true).await.unwrap();
    let bookkeeper = laravel::resolve::<BookkeeperService>().await.unwrap();
    assert!(bookkeeper.forget(&current).await.unwrap());
    stale.deposit(3, None, true).await.unwrap();
    assert_eq!(stale.available_balance().await.unwrap(), "45");
    assert_eq!(
        jwallet::persistence::read_balance(&current).await.unwrap(),
        "45"
    );
    assert_eq!(current.balance().await.unwrap(), "45");
}
