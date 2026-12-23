use crate::{Error, PackageException};
fn app() -> laravel::Application {
    laravel::Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_envs([
            ("DB_CONNECTION", "sqlite"),
            ("DATABASE_URL", "sqlite::memory:"),
        ])
        .create()
}
#[derive(Debug)]
struct CallbackFailure;
impl std::fmt::Display for CallbackFailure {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("actual typed callback failure")
    }
}
impl std::error::Error for CallbackFailure {}
impl PackageException for CallbackFailure {
    fn identity(&self) -> &'static str {
        "JwalletTest\\CallbackFailure"
    }
    fn code(&self) -> &str {
        "91"
    }
}
#[laravel::test(app=app)]
async fn explicit_framework_transport_retains_the_logical_after_commit_error(
    _app: laravel::Application,
) {
    let expected =
        Error::from_package(CallbackFailure).with_previous(Error::runtime("actual earlier cause"));
    let actual = expected.clone();
    let failed = laravel::db::transaction(async |_tx| {
        laravel::db::after_commit(move || async move { Err(actual.into_framework()) }).await?;
        Ok(())
    })
    .await
    .expect_err("the native callback actually fails after commit");
    assert!(failed.is::<laravel::db::AfterCommitError>());
    let observed = Error::from_framework_transport(failed);
    assert!(
        observed.same_instance(&expected),
        "actual recovered error: {observed:?}"
    );
    assert_eq!(observed.code(), "91");
    assert!(
        observed
            .previous()
            .unwrap()
            .same_instance(expected.previous().unwrap())
    );
}
