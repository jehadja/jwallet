// Ported from bavix/laravel-wallet (MIT), commit 8d1b74ba3d24e98821fe4391633b7d910a91159a.
// Source: tests/Units/Service/WalletConfigureTest.php.
use jwallet::config::WalletConfigure;

#[laravel::test(app = crate::observer::create_app)]
async fn test_ignore_migrations(_app: laravel::Application) {
    let configuration = laravel::resolve::<WalletConfigure>().await.unwrap();
    let __guard = crate::observer::Guard::enter().await;
    let __recorder = __guard.recorder();
    assert!(crate::observer::checkpoint(
        &__recorder,
        1,
        crate::observer::observe_call(&__recorder, 1, "isRunsMigrations", || {
            configuration.is_runs_migrations()
        })
    ));
    crate::observer::observe_call(&__recorder, 2, "ignoreMigrations", || {
        configuration.ignore_migrations()
    });
    assert!(!crate::observer::checkpoint(
        &__recorder,
        2,
        crate::observer::observe_call(&__recorder, 3, "isRunsMigrations", || {
            configuration.is_runs_migrations()
        })
    ));
    crate::observer::observe_call(&__recorder, 4, "reset", || configuration.reset());
    assert!(crate::observer::checkpoint(
        &__recorder,
        3,
        crate::observer::observe_call(&__recorder, 5, "isRunsMigrations", || {
            configuration.is_runs_migrations()
        })
    ));
}
