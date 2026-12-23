//! Derived Purchase original; expectations remain native and independent.
#[path = "purchase_metadata_observer.rs"]
mod observer;
#[allow(dead_code, unused_imports)]
#[path = "../../../tests/support/mod.rs"]
mod support;
mod originals {
    #[laravel::test(app=crate::observer::create_app)]
    async fn test_purchase_table_name(_app: laravel::Application) {
        let __guard = crate::observer::Guard::enter().await;
        let __recorder = __guard.recorder();

        let fixtures = crate::support::fixture_inputs::begin_case(
            "Bavix\\Wallet\\Test\\Units\\Domain\\ModelTableTest::test_purchase_table_name",
        )
        .await
        .unwrap();

        crate::observer::observed_eq!(
            &*__recorder,
            crate::observer::observe_get_table(&__recorder, || async {
                laravel::resolve::<jwallet::models::Purchase>()
                    .await
                    .unwrap()
                    .get_table()
            })
            .await,
            "purchase"
        );
        fixtures.finish().unwrap();
    }
}
