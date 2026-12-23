// Ported from bavix/laravel-wallet (MIT), commit 8d1b74ba3d24e98821fe4391633b7d910a91159a.
// Source: tests/Units/Service/BookkeeperTest.php.

use jwallet::bookkeeper::BookkeeperService;

#[laravel::test(app = crate::support::create_app)]
async fn test_sync(_app: laravel::Application) {
    let fixtures = crate::support::fixture_inputs::begin_case(
        "Bavix\\Wallet\\Test\\Units\\Service\\BookkeeperTest::test_sync",
    )
    .await
    .unwrap();
    let buyer = fixtures.buyer().await.unwrap();
    let booker = laravel::resolve::<BookkeeperService>().await.unwrap();
    assert!(
        booker
            .sync(buyer.wallet().await.unwrap().as_ref(), 42)
            .await
            .unwrap()
    );
    assert_eq!(
        booker
            .amount(buyer.wallet().await.unwrap().as_ref())
            .await
            .unwrap(),
        "42"
    );
    fixtures.finish().unwrap();
}

#[laravel::test(app = crate::support::create_app)]
async fn test_amount(_app: laravel::Application) {
    let fixtures = crate::support::fixture_inputs::begin_case(
        "Bavix\\Wallet\\Test\\Units\\Service\\BookkeeperTest::test_amount",
    )
    .await
    .unwrap();
    let buyer = fixtures.buyer().await.unwrap();
    buyer.deposit(42).await.unwrap();
    buyer.withdraw(11).await.unwrap();
    buyer.deposit(1).await.unwrap();
    let booker = laravel::resolve::<BookkeeperService>().await.unwrap();
    assert_eq!(
        booker
            .amount(buyer.wallet().await.unwrap().as_ref())
            .await
            .unwrap(),
        "32"
    );
    fixtures.finish().unwrap();
}

#[laravel::test(app = crate::support::create_app)]
async fn test_increase(_app: laravel::Application) {
    let fixtures = crate::support::fixture_inputs::begin_case(
        "Bavix\\Wallet\\Test\\Units\\Service\\BookkeeperTest::test_increase",
    )
    .await
    .unwrap();
    let buyer = fixtures.buyer().await.unwrap();
    let booker = laravel::resolve::<BookkeeperService>().await.unwrap();
    assert_eq!(
        booker
            .increase(buyer.wallet().await.unwrap().as_ref(), 5)
            .await
            .unwrap(),
        "5"
    );
    assert!(
        booker
            .forget(buyer.wallet().await.unwrap().as_ref())
            .await
            .unwrap()
    );
    assert_eq!(
        booker
            .amount(buyer.wallet().await.unwrap().as_ref())
            .await
            .unwrap(),
        "0"
    );
    fixtures.finish().unwrap();
}

#[laravel::test(app = crate::support::create_app)]
async fn test_multi_increase(_app: laravel::Application) {
    let fixtures = crate::support::fixture_inputs::begin_case(
        "Bavix\\Wallet\\Test\\Units\\Service\\BookkeeperTest::test_multi_increase",
    )
    .await
    .unwrap();
    let buyer = fixtures.buyer().await.unwrap();
    let booker = laravel::resolve::<BookkeeperService>().await.unwrap();
    let expected = vec![(buyer.wallet().await.unwrap().uuid(), "5".to_owned())];
    let actual = booker
        .multi_increase(
            vec![(
                buyer.wallet().await.unwrap().uuid(),
                buyer.wallet().await.unwrap(),
            )],
            vec![(buyer.wallet().await.unwrap().uuid(), 5.into())],
        )
        .await
        .unwrap();
    assert_eq!(actual, expected);
    assert!(
        booker
            .forget(buyer.wallet().await.unwrap().as_ref())
            .await
            .unwrap()
    );
    assert_eq!(
        booker
            .amount(buyer.wallet().await.unwrap().as_ref())
            .await
            .unwrap(),
        "0"
    );
    fixtures.finish().unwrap();
}
