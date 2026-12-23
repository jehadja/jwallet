// Ported from bavix/laravel-wallet (MIT), commit 8d1b74ba3d24e98821fe4391633b7d910a91159a.
// Source: tests/Units/Service/LockServiceTest.php.
use jwallet::Error;
use jwallet::lock::LockService;

#[laravel::test(app = crate::support::create_app)]
async fn test_block(_app: laravel::Application) {
    let key = "Bavix\\Wallet\\Test\\Units\\Service\\LockServiceTest::test_block";
    let lock = laravel::resolve::<LockService>().await.unwrap();
    let message = lock.block(key, async || Ok("hello world")).await.unwrap();
    assert_eq!(message, "hello world");
    let message = lock.block(key, async || Ok("hello world")).await.unwrap();
    assert_eq!(message, "hello world");
    #[expect(
        clippy::assertions_on_constants,
        reason = "Retain original PHPUnit literal checkpoint"
    )]
    {
        assert!(true);
    }
}

#[laravel::test(app = crate::support::create_app)]
async fn test_lock_failed(_app: laravel::Application) {
    let key = "Bavix\\Wallet\\Test\\Units\\Service\\LockServiceTest::test_lock_failed";
    let lock = laravel::resolve::<LockService>().await.unwrap();
    let result = lock
        .block(key, async || {
            Err::<(), Error>(Error::runtime("hello world"))
        })
        .await;
    if let Err(error) = result {
        assert_eq!(error.message(), "hello world");
    }
    let message = lock.block(key, async || Ok("hello world")).await.unwrap();
    assert_eq!(message, "hello world");
    #[expect(
        clippy::assertions_on_constants,
        reason = "Retain original PHPUnit literal checkpoint"
    )]
    {
        assert!(true);
    }
}

#[laravel::test(app = crate::support::create_app)]
async fn test_lock_deep(_app: laravel::Application) {
    let key = "Bavix\\Wallet\\Test\\Units\\Service\\LockServiceTest::test_lock_deep";
    let lock = laravel::resolve::<LockService>().await.unwrap();
    assert!(!lock.is_blocked(key));
    let message = lock
        .block(key, async || {
            lock.block(key, async || Ok("hello world")).await
        })
        .await
        .unwrap();
    assert_eq!(message, "hello world");
    #[expect(
        clippy::assertions_on_constants,
        reason = "Retain original PHPUnit literal checkpoint"
    )]
    {
        assert!(true);
    }
    assert!(!lock.is_blocked(key));
    let is_blocked = lock
        .block(key, async || Ok(lock.is_blocked(key)))
        .await
        .unwrap();
    assert!(is_blocked);
    assert!(!lock.is_blocked(key));
}

#[laravel::test(app = crate::support::create_app)]
async fn test_in_transaction_lockable(_app: laravel::Application) {
    let key1 =
        "Bavix\\Wallet\\Test\\Units\\Service\\LockServiceTest::test_in_transaction_lockable1";
    let key2 =
        "Bavix\\Wallet\\Test\\Units\\Service\\LockServiceTest::test_in_transaction_lockable2";
    let lock = laravel::resolve::<LockService>().await.unwrap();
    assert!(!lock.is_blocked(key1));
    assert!(!lock.is_blocked(key2));
    let blocked1 = lock
        .block(key1, async || Ok(lock.is_blocked(key1)))
        .await
        .unwrap();
    assert!(blocked1);
    assert!(!lock.is_blocked(key1));
    assert!(!lock.is_blocked(key2));
    let blocked2 = lock
        .block(key2, async || Ok(lock.is_blocked(key2)))
        .await
        .unwrap();
    assert!(blocked2);
    assert!(!lock.is_blocked(key1));
    assert!(!lock.is_blocked(key2));

    let mut transaction = laravel::db::begin().await.unwrap();
    transaction
        .scope(async |_| {
            let blocked1 = lock
                .block(key1, async || Ok(lock.is_blocked(key1)))
                .await
                .unwrap();
            assert!(blocked1);
            assert!(lock.is_blocked(key1));
            assert!(!lock.is_blocked(key2));
            let blocked2 = lock
                .block(key2, async || Ok(lock.is_blocked(key2)))
                .await
                .unwrap();
            assert!(blocked2);
            assert!(lock.is_blocked(key1));
            assert!(lock.is_blocked(key2));
            Ok(())
        })
        .await
        .unwrap();
    transaction.commit().await.unwrap();

    assert!(lock.is_blocked(key1));
    assert!(lock.is_blocked(key2));
    lock.releases(&[key1, key2]).await.unwrap();
    assert!(!lock.is_blocked(key1));
    assert!(!lock.is_blocked(key2));
}
