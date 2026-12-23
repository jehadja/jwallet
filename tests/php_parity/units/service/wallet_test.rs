// Ported from bavix/laravel-wallet (MIT), commit 8d1b74ba3d24e98821fe4391633b7d910a91159a.
// Source: tests/Units/Service/WalletTest.php.

use jwallet::{
    Error, ErrorKind, identifier::IdentifierFactoryService, models::Wallet,
    records::AttributeValue, state::WalletKey, wallet::WalletService,
};
use md5::{Digest, Md5};
type ScenarioError = Box<dyn std::error::Error + Send + Sync>;
fn integer_key(wallet: &Wallet) -> i64 {
    // PHP's service parameter is strict int, and the configured model's key cast is int.
    match wallet.key() {
        Some(WalletKey::Integer(key)) => key,
        _ => panic!("source strict integer model-key argument"),
    }
}
fn expect_missing(failure: ScenarioError) {
    let error = failure
        .downcast_ref::<Error>()
        .expect("actual source ModelNotFound, not unrelated transport failure");
    assert_eq!(error.kind(), ErrorKind::ModelNotFound);
    assert_eq!(error.code(), "2048");
}
fn md5_name(value: &str) -> String {
    Md5::digest(value.as_bytes())
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

#[laravel::test(app=crate::support::create_app)]
async fn test_find_by(_app: laravel::Application) {
    let fixtures = crate::support::fixture_inputs::begin_case(
        "Bavix\\Wallet\\Test\\Units\\Service\\WalletTest::test_find_by",
    )
    .await
    .unwrap();
    let buyer = fixtures.buyer().await.unwrap();
    let uuid_factory = laravel::resolve::<dyn IdentifierFactoryService>()
        .await
        .unwrap();
    let wallet_service = laravel::resolve::<WalletService>().await.unwrap();
    let uuid = uuid_factory.generate().unwrap();
    assert!(
        wallet_service
            .find_by_slug(&buyer, "default")
            .await
            .unwrap()
            .is_none()
    );
    assert!(wallet_service.find_by_uuid(&uuid).await.unwrap().is_none());
    assert!(wallet_service.find_by_id(-1).await.unwrap().is_none());
    buyer
        .wallet()
        .await
        .unwrap()
        .set_uuid(uuid.clone())
        .unwrap();
    buyer.deposit(100).await.unwrap();
    assert!(
        wallet_service
            .find_by_slug(&buyer, "default")
            .await
            .unwrap()
            .is_some()
    );
    assert!(wallet_service.find_by_uuid(&uuid).await.unwrap().is_some());
    assert!(
        wallet_service
            .find_by_id(integer_key(buyer.wallet().await.unwrap().as_ref()))
            .await
            .unwrap()
            .is_some()
    );
    fixtures.finish().unwrap();
}

#[laravel::test(app=crate::support::create_app)]
async fn test_get_by_slug(_app: laravel::Application) {
    let fixtures = crate::support::fixture_inputs::begin_case(
        "Bavix\\Wallet\\Test\\Units\\Service\\WalletTest::test_get_by_slug",
    )
    .await
    .unwrap();
    let scenario: Result<(), ScenarioError> = async {
        let buyer = fixtures.buyer().await?;
        let wallet_service = laravel::resolve::<WalletService>()
            .await
            .map_err(Error::from_framework_transport)?;
        wallet_service.get_by_slug(&buyer, "default").await?;
        Ok(())
    }
    .await;
    fixtures.finish().unwrap();
    expect_missing(scenario.unwrap_err());
}

#[laravel::test(app=crate::support::create_app)]
async fn test_get_by_id(_app: laravel::Application) {
    let fixtures = crate::support::fixture_inputs::begin_case(
        "Bavix\\Wallet\\Test\\Units\\Service\\WalletTest::test_get_by_id",
    )
    .await
    .unwrap();
    let scenario: Result<(), ScenarioError> = async {
        laravel::resolve::<WalletService>()
            .await
            .map_err(Error::from_framework_transport)?
            .get_by_id(-1)
            .await?;
        Ok(())
    }
    .await;
    fixtures.finish().unwrap();
    expect_missing(scenario.unwrap_err());
}

#[laravel::test(app=crate::support::create_app)]
async fn test_create_wallet_with_uuid(_app: laravel::Application) {
    let fixtures = crate::support::fixture_inputs::begin_case(
        "Bavix\\Wallet\\Test\\Units\\Service\\WalletTest::test_create_wallet_with_uuid",
    )
    .await
    .unwrap();
    let user = fixtures.user_multi().await.unwrap();
    let uuid_factory = laravel::resolve::<dyn IdentifierFactoryService>()
        .await
        .unwrap();
    let uuids: Vec<_> = (1..=10).map(|_| uuid_factory.generate().unwrap()).collect();
    for uuid in &uuids {
        user.create_wallet(vec![
            ("uuid".into(), AttributeValue::Text(uuid.clone())),
            ("name".into(), AttributeValue::Text(md5_name(uuid))),
        ])
        .await
        .unwrap();
    }
    assert_eq!(user.wallets().await.unwrap().count().await.unwrap(), 10);
    assert_eq!(
        user.wallets()
            .await
            .unwrap()
            .where_in_uuids(&uuids)
            .count()
            .await
            .unwrap(),
        10
    );
    fixtures.finish().unwrap();
}

#[laravel::test(app=crate::support::create_app)]
async fn test_get_by_uuid(_app: laravel::Application) {
    let fixtures = crate::support::fixture_inputs::begin_case(
        "Bavix\\Wallet\\Test\\Units\\Service\\WalletTest::test_get_by_uuid",
    )
    .await
    .unwrap();
    let scenario: Result<(), ScenarioError> = async {
        let uuid_factory = laravel::resolve::<dyn IdentifierFactoryService>()
            .await
            .map_err(Error::from_framework_transport)?;
        laravel::resolve::<WalletService>()
            .await
            .map_err(Error::from_framework_transport)?
            .get_by_uuid(&uuid_factory.generate()?)
            .await?;
        Ok(())
    }
    .await;
    fixtures.finish().unwrap();
    expect_missing(scenario.unwrap_err());
}
