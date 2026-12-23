// Ported from bavix/laravel-wallet (MIT), commit 8d1b74ba3d24e98821fe4391633b7d910a91159a.
// Source: tests/Units/Service/DatabaseTest.php.
use jwallet::database::DatabaseService;
use jwallet::{Error, ErrorKind};

#[laravel::test(app = crate::support::create_app)]
async fn test_check_code(_app: laravel::Application) {
    let service = laravel::resolve::<DatabaseService>().await.unwrap();
    let error = service
        .transaction(async || Err::<(), Error>(Error::runtime("hello")))
        .await
        .unwrap_err();
    assert_eq!(error.kind(), ErrorKind::TransactionFailed);
    assert_eq!(error.code(), "1024");
    assert!(
        error
            .message()
            .contains("Transaction failed. Message: hello")
    );
}
