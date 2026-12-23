// Ported from bavix/laravel-wallet (MIT), commit 8d1b74ba3d24e98821fe4391633b7d910a91159a.
// Source: tests/Units/Service/WalletConfigureTest.php.
use jwallet::config::WalletConfigure;

#[laravel::test(app = crate::support::create_app)]
async fn test_ignore_migrations(_app: laravel::Application) {
    let configuration = laravel::resolve::<WalletConfigure>().await.unwrap();
    assert!(configuration.is_runs_migrations());
    configuration.ignore_migrations();
    assert!(!configuration.is_runs_migrations());
    configuration.reset();
    assert!(configuration.is_runs_migrations());
}
