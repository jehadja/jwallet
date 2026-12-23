// Ported from bavix/laravel-wallet (MIT), commit 8d1b74ba3d24e98821fe4391633b7d910a91159a.
// Source: tests/Units/Service/AtomicServiceTest.php.
use crate::support::buyers::Buyer;
use jwallet::{Error, atomic::AtomicService, models::WalletTarget};

#[laravel::test(app = crate::support::create_app)]
async fn test_block(_app: laravel::Application) {
    let fixtures = crate::support::fixture_inputs::begin_case(
        "Bavix\\Wallet\\Test\\Units\\Service\\AtomicServiceTest::test_block",
    )
    .await
    .unwrap();
    let atomic = laravel::resolve::<AtomicService>().await.unwrap();
    let user1 = fixtures.buyer().await.unwrap();
    let user2 = fixtures.buyer().await.unwrap();
    user1.deposit(1000).await.unwrap();
    let wallet1 = user1.wallet().await.unwrap();
    let wallet2 = user2.wallet().await.unwrap();
    atomic
        .blocks(
            vec![
                WalletTarget::Wallet(&wallet1),
                WalletTarget::Wallet(&wallet2),
            ],
            async || {
                Ok(vec![
                    user1.transfer(&user2, 500).await?,
                    user1.transfer(&user2, 500).await?,
                    user2.transfer(&user1, 500).await?,
                ])
            },
        )
        .await
        .unwrap();
    assert_eq!(user2.transfers().await.unwrap().count().await.unwrap(), 1);
    assert_eq!(
        user2
            .received_transfers()
            .await
            .unwrap()
            .count()
            .await
            .unwrap(),
        2
    );
    assert_eq!(user1.transfers().await.unwrap().count().await.unwrap(), 2);
    assert_eq!(
        user1
            .received_transfers()
            .await
            .unwrap()
            .count()
            .await
            .unwrap(),
        1
    );
    assert_eq!(
        user2.transactions().await.unwrap().count().await.unwrap(),
        3
    );
    assert_eq!(
        user1.transactions().await.unwrap().count().await.unwrap(),
        4
    );
    assert_eq!(user1.balance_int().await.unwrap(), 500);
    assert_eq!(user2.balance_int().await.unwrap(), 500);
    fixtures.finish().unwrap();
}

#[laravel::test(app = crate::support::create_app)]
async fn test_block_iter3(_app: laravel::Application) {
    let fixtures = crate::support::fixture_inputs::begin_case(
        "Bavix\\Wallet\\Test\\Units\\Service\\AtomicServiceTest::test_block_iter3",
    )
    .await
    .unwrap();
    let atomic_service = laravel::resolve::<AtomicService>().await.unwrap();
    let user = fixtures.buyer().await.unwrap();
    let iterations: i64 = 3;
    assert_eq!(user.balance_int().await.unwrap(), 0);
    for _i in 1..=iterations {
        atomic_service
            .block(WalletTarget::Holder(&user), async || {
                user.force_withdraw(1000).await?;
                user.force_withdraw(1000).await?;
                user.force_withdraw(1000).await?;
                user.deposit(5000).await?;
                Ok(())
            })
            .await
            .unwrap();
    }
    assert_eq!(user.balance_int().await.unwrap(), iterations * 2000);
    fixtures.finish().unwrap();
}

#[laravel::test(app = crate::support::create_app)]
async fn test_rollback(_app: laravel::Application) {
    let fixtures = crate::support::fixture_inputs::begin_case(
        "Bavix\\Wallet\\Test\\Units\\Service\\AtomicServiceTest::test_rollback",
    )
    .await
    .unwrap();
    let atomic = laravel::resolve::<AtomicService>().await.unwrap();
    let user = fixtures.buyer().await.unwrap();
    user.deposit(1000).await.unwrap();
    assert_eq!(user.balance_int().await.unwrap(), 1000);
    let attempted = atomic
        .block(WalletTarget::Holder(&user), async || {
            user.force_withdraw(1000).await?;
            user.force_withdraw(1000).await?;
            user.force_withdraw(1000).await?;
            user.deposit(5000).await?;
            Err::<(), Error>(Error::exception(""))
        })
        .await;
    if attempted.is_ok() {
        // Source's unreachable sentinel is inside a broad catch and is itself swallowed.
        #[expect(
            clippy::assertions_on_constants,
            reason = "Preserve the original swallowed unreachable sentinel"
        )]
        {
            let _ = std::panic::catch_unwind(|| assert!(false));
        }
    }
    // The source deliberately catches any throwable without imposing a must-throw guard.
    assert!(
        user.wallet()
            .await
            .unwrap()
            .refresh_balance()
            .await
            .unwrap()
    );
    let user_from_db = Buyer::find(user.key())
        .await
        .unwrap()
        .expect("source fresh Buyer query finds persisted row");
    assert_eq!(user_from_db.balance_int().await.unwrap(), 1000);
    assert_eq!(user.balance_int().await.unwrap(), 1000);
    fixtures.finish().unwrap();
}
