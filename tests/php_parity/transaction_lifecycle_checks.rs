//! Real wallet SQL/model/cache lifecycle under package and native transactions.
use crate::support::users::{User, UserFactory};
use jwallet::{
    Error, ErrorKind, bookkeeper::BookkeeperService, config::WalletTables,
    database::DatabaseService,
};

async fn funded() -> User {
    let user = UserFactory::create().await.unwrap();
    user.deposit(100).await.unwrap();
    assert_eq!(user.balance_int().await.unwrap(), 100);
    let wallet = user.wallet().await.unwrap();
    assert_eq!(
        wallet.raw_original_balance(),
        jwallet::NumberInput::Text("100".into())
    );
    let bookkeeper = laravel::resolve::<BookkeeperService>().await.unwrap();
    assert_eq!(bookkeeper.amount(&wallet).await.unwrap(), "100");
    user
}

async fn assert_unchanged(user: &User) {
    assert_eq!(user.balance_int().await.unwrap(), 100);
    let wallet = user.wallet().await.unwrap();
    assert_eq!(
        wallet.raw_original_balance(),
        jwallet::NumberInput::Text("100".into())
    );
    let bookkeeper = laravel::resolve::<BookkeeperService>().await.unwrap();
    assert_eq!(bookkeeper.amount(&wallet).await.unwrap(), "100");
    let tables = laravel::resolve::<WalletTables>().await.unwrap();
    assert_eq!(
        laravel::db::table(tables.physical(&tables.wallet))
            .filter(laravel::db::col("balance").eq("100"))
            .count()
            .await
            .unwrap(),
        1
    );
    assert_eq!(
        laravel::db::table(tables.physical(&tables.transaction))
            .count()
            .await
            .unwrap(),
        1
    );
}

#[laravel::test(app = crate::support::create_app)]
async fn existing_wallet_and_warm_cache_are_ready(_app: laravel::Application) {
    let user = funded().await;
    assert_unchanged(&user).await;
}

#[laravel::test(app = crate::support::create_app)]
async fn outer_commit_updates_retained_original_and_warm_cache(_app: laravel::Application) {
    let user = funded().await;
    let wallet = user.wallet().await.unwrap();
    let database = laravel::resolve::<DatabaseService>().await.unwrap();
    let result = database
        .transaction(async || {
            user.deposit(20).await?;
            assert_eq!(user.balance_int().await?, 120);
            assert_eq!(
                wallet.raw_original_balance(),
                jwallet::NumberInput::Text("100".into()),
                "original balance synchronizes only on the outer commit"
            );
            Ok(true)
        })
        .await
        .unwrap();
    assert!(result);
    assert_eq!(
        wallet.raw_original_balance(),
        jwallet::NumberInput::Text("120".into())
    );
    assert_eq!(user.balance_int().await.unwrap(), 120);
    assert_eq!(
        laravel::resolve::<BookkeeperService>()
            .await
            .unwrap()
            .amount(&wallet)
            .await
            .unwrap(),
        "120"
    );
    let tables = laravel::resolve::<WalletTables>().await.unwrap();
    assert_eq!(
        laravel::db::table(tables.physical(&tables.wallet))
            .filter(laravel::db::col("balance").eq("120"))
            .count()
            .await
            .unwrap(),
        1
    );
    assert_eq!(
        laravel::db::table(tables.physical(&tables.transaction))
            .count()
            .await
            .unwrap(),
        2
    );
}

#[laravel::test(app = crate::support::create_app)]
async fn outer_throw_restores_balance_original_cache_and_actual_cause(_app: laravel::Application) {
    let user = funded().await;
    let failure = Error::runtime("actual outer crash");
    let database = laravel::resolve::<DatabaseService>().await.unwrap();
    let error = database
        .transaction(async || {
            user.withdraw(40).await?;
            assert_eq!(user.balance_int().await?, 60);
            Err::<(), _>(failure.clone())
        })
        .await
        .unwrap_err();
    assert_eq!(
        (error.kind(), error.code()),
        (ErrorKind::TransactionFailed, "1024")
    );
    assert!(error.previous().unwrap().same_instance(&failure));
    assert_unchanged(&user).await;
}

#[laravel::test(app = crate::support::create_app)]
async fn false_result_rolls_back_financial_effects_and_returns_false(_app: laravel::Application) {
    let user = funded().await;
    let database = laravel::resolve::<DatabaseService>().await.unwrap();
    let result = database
        .transaction(async || {
            user.withdraw(40).await?;
            assert_eq!(user.balance_int().await?, 60);
            Ok(false)
        })
        .await
        .unwrap();
    assert!(!result);
    assert_unchanged(&user).await;
}

#[laravel::test(app = crate::support::create_app)]
async fn empty_result_rolls_back_financial_effects_and_returns_the_empty_value(
    _app: laravel::Application,
) {
    let user = funded().await;
    let database = laravel::resolve::<DatabaseService>().await.unwrap();
    let result = database
        .transaction(async || {
            user.deposit(20).await?;
            assert_eq!(user.balance_int().await?, 120);
            Ok(Vec::<String>::new())
        })
        .await
        .unwrap();
    assert!(result.is_empty());
    assert_unchanged(&user).await;
}

#[laravel::test(app = crate::support::create_app)]
async fn native_outer_rollback_restores_state_and_releases_retained_lock(
    _app: laravel::Application,
) {
    let user = funded().await;
    let failure = Error::runtime("actual native rollback");
    let result = laravel::db::transaction(async |_tx| {
        user.withdraw(40).await.map_err(laravel::Error::from)?;
        assert_eq!(user.balance_int().await.map_err(laravel::Error::from)?, 60);
        Err::<(), laravel::Error>(failure.clone().into())
    })
    .await;
    assert!(
        result
            .unwrap_err()
            .downcast_ref::<Error>()
            .unwrap()
            .same_instance(&failure)
    );
    assert_unchanged(&user).await;
    let wallet = user.wallet().await.unwrap();
    let lock = laravel::resolve::<jwallet::lock::LockService>()
        .await
        .unwrap();
    assert!(!lock.is_blocked(&wallet.uuid()));
    // SDK rollback drops callback guards; backend release may finish in background.
    // Successful exclusive reacquisition proves cleanup completed without a scheduling sleep.
    laravel::cache::store("memory")
        .unwrap()
        .lock(
            &format!("wallet_lock::{}", wallet.uuid()),
            std::time::Duration::from_secs(2),
        )
        .block(std::time::Duration::from_secs(1))
        .get(|| async { Ok(()) })
        .await
        .unwrap();
}

#[laravel::test(app = crate::support::create_app)]
async fn nested_native_commit_keeps_the_final_parent_balance_in_every_projection(
    _app: laravel::Application,
) {
    let user = funded().await;
    let wallet = user.wallet().await.unwrap();
    laravel::db::transaction(async |_root| {
        user.deposit(20).await.map_err(laravel::Error::from)?;
        laravel::db::transaction(async |_savepoint| {
            user.deposit(30).await.map_err(laravel::Error::from)?;
            Ok(())
        })
        .await?;
        user.deposit(10).await.map_err(laravel::Error::from)?;
        assert_eq!(user.balance_int().await.map_err(laravel::Error::from)?, 160);
        assert_eq!(
            wallet.raw_original_balance(),
            jwallet::NumberInput::Text("100".into())
        );
        Ok(())
    })
    .await
    .unwrap();
    assert_eq!(user.balance_int().await.unwrap(), 160);
    assert_eq!(
        wallet.raw_original_balance(),
        jwallet::NumberInput::Text("160".into())
    );
    assert_eq!(
        laravel::resolve::<BookkeeperService>()
            .await
            .unwrap()
            .amount(&wallet)
            .await
            .unwrap(),
        "160"
    );
    let tables = laravel::resolve::<WalletTables>().await.unwrap();
    assert_eq!(
        laravel::db::table(tables.physical(&tables.wallet))
            .filter(laravel::db::col("balance").eq("160"))
            .count()
            .await
            .unwrap(),
        1
    );
    assert_eq!(
        laravel::db::table(tables.physical(&tables.transaction))
            .count()
            .await
            .unwrap(),
        4
    );
}

#[laravel::test(app = crate::support::create_app)]
async fn rollback_then_successful_movement_does_not_reuse_pending_state_or_locks(
    _app: laravel::Application,
) {
    let user = funded().await;
    let database = laravel::resolve::<DatabaseService>().await.unwrap();
    assert!(
        !database
            .transaction(async || {
                user.withdraw(40).await?;
                Ok(false)
            })
            .await
            .unwrap()
    );
    assert_unchanged(&user).await;
    user.deposit(25).await.unwrap();
    assert_eq!(user.balance_int().await.unwrap(), 125);
    let wallet = user.wallet().await.unwrap();
    assert_eq!(
        wallet.raw_original_balance(),
        jwallet::NumberInput::Text("125".into())
    );
    assert_eq!(
        laravel::resolve::<BookkeeperService>()
            .await
            .unwrap()
            .amount(&wallet)
            .await
            .unwrap(),
        "125"
    );
    let tables = laravel::resolve::<WalletTables>().await.unwrap();
    assert_eq!(
        laravel::db::table(tables.physical(&tables.wallet))
            .filter(laravel::db::col("balance").eq("125"))
            .count()
            .await
            .unwrap(),
        1
    );
    assert_eq!(
        laravel::db::table(tables.physical(&tables.transaction))
            .count()
            .await
            .unwrap(),
        2
    );
}
