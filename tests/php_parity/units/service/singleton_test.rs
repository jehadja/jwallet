// Ported from bavix/laravel-wallet (MIT), commit 8d1b74ba3d24e98821fe4391633b7d910a91159a.
// Source: tests/Units/Service/SingletonTest.php; retain actual referent identity.
use crate::support::models::{
    TestTransaction as Transaction, TestTransfer as Transfer, TestWallet as Wallet,
};
use jwallet::cart::Cart;
use jwallet::database::DatabaseService;
use jwallet::math::MathOperations;

#[laravel::test(app = crate::support::create_app)]
async fn test_cart(_app: laravel::Application) {
    let first = laravel::resolve::<Cart>().await.unwrap();
    let second = laravel::resolve::<Cart>().await.unwrap();
    assert!(!std::ptr::eq(&*first, &*second));
}

#[laravel::test(app = crate::support::create_app)]
async fn test_math_interface(_app: laravel::Application) {
    let first = laravel::resolve::<dyn MathOperations>().await.unwrap();
    let second = laravel::resolve::<dyn MathOperations>().await.unwrap();
    assert!(std::ptr::eq(&*first, &*second));
}

#[laravel::test(app = crate::support::create_app)]
async fn test_transaction(_app: laravel::Application) {
    let first = laravel::resolve::<Transaction>().await.unwrap();
    let second = laravel::resolve::<Transaction>().await.unwrap();
    assert!(!std::ptr::eq(&*first, &*second));
}

#[laravel::test(app = crate::support::create_app)]
async fn test_transfer(_app: laravel::Application) {
    let first = laravel::resolve::<Transfer>().await.unwrap();
    let second = laravel::resolve::<Transfer>().await.unwrap();
    assert!(!std::ptr::eq(&*first, &*second));
}

#[laravel::test(app = crate::support::create_app)]
async fn test_wallet(_app: laravel::Application) {
    let first = laravel::resolve::<Wallet>().await.unwrap();
    let second = laravel::resolve::<Wallet>().await.unwrap();
    assert!(!std::ptr::eq(&*first, &*second));
}

#[laravel::test(app = crate::support::create_app)]
async fn test_database_service(_app: laravel::Application) {
    let first = laravel::resolve::<DatabaseService>().await.unwrap();
    let second = laravel::resolve::<DatabaseService>().await.unwrap();
    assert!(std::ptr::eq(&*first, &*second));
}
