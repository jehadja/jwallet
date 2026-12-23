// Ported from bavix/laravel-wallet (MIT), commit 8d1b74ba3d24e98821fe4391633b7d910a91159a.
// Source: tests/Units/Service/DeferrableTest.php.
use jwallet::{DeferredServiceProvider, JwalletServiceProvider};

// Rust's compile-time interface bound maps the source assertInstanceOf contract.
fn require_deferred_provider<T: DeferredServiceProvider>(_: &T) {}

#[laravel::test(app = crate::support::create_app)]
async fn test_check_deferrable_provider(_app: laravel::Application) {
    let provider = laravel::resolve::<JwalletServiceProvider>().await.unwrap();
    require_deferred_provider(&*provider);
    assert!(!provider.provides().is_empty());
}
