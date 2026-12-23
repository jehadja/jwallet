// Ported from bavix/laravel-wallet (MIT), commit 8d1b74ba3d24e98821fe4391633b7d910a91159a.
// Source: tests/Units/Domain/EventTest.php.
// Source registration is mapped to each real host builder before any wallet operation.
use crate::support::events::UnknownEventException;
use jwallet::{Error, models::WalletOwner};
use laravel::time::Dates;
use sha2::{Digest, Sha256};
type ScenarioError = Box<dyn std::error::Error + Send + Sync>;
fn hash(message: &str) -> String {
    Sha256::digest(message.as_bytes())
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}
fn atom(value: &laravel::time::ZonedDateTime) -> String {
    value.format("%Y-%m-%dT%H:%M:%S%:z")
}
fn require_transaction(_: &std::sync::Arc<jwallet::models::Transaction>) {}
fn expect_unknown(failure: ScenarioError) -> Error {
    let error = *failure
        .downcast::<Error>()
        .expect("actual package event error, not an unrelated native failure");
    assert!(error.package_exception::<UnknownEventException>().is_some());
    error
}

#[laravel::test(app=crate::support::events::create_uuid_listener_app)]
async fn test_balance_updated_throw_uuid_listener(_app: laravel::Application) {
    let fixtures = crate::support::fixture_inputs::begin_case(
        "Bavix\\Wallet\\Test\\Units\\Domain\\EventTest::test_balance_updated_throw_uuid_listener",
    )
    .await
    .unwrap();
    let buyer = fixtures.buyer().await.unwrap();
    assert_eq!(
        buyer.wallet().await.unwrap().balance_int().await.unwrap(),
        0
    );
    assert!(buyer.wallet().await.unwrap().save_quietly().await.unwrap());
    let mut message = None;
    let mut code = None;
    // Expectations become active in source declaration order, including argument evaluation.
    let scenario: Result<(), ScenarioError> = async {
        message = Some(buyer.wallet().await?.uuid());
        code = Some(123 + crate::support::php_wallet_key_int(buyer.wallet().await?.key()));
        buyer.deposit(123).await?;
        Ok(())
    }
    .await;
    fixtures.finish().unwrap();
    let error = expect_unknown(scenario.unwrap_err());
    if let Some(message) = message {
        assert!(error.message().contains(&message));
    }
    if let Some(code) = code {
        assert_eq!(error.code(), code.to_string());
    }
}

#[laravel::test(app=crate::support::events::create_id_listener_app)]
async fn test_balance_updated_throw_id_listener(_app: laravel::Application) {
    let fixtures = crate::support::fixture_inputs::begin_case(
        "Bavix\\Wallet\\Test\\Units\\Domain\\EventTest::test_balance_updated_throw_id_listener",
    )
    .await
    .unwrap();
    let buyer = fixtures.buyer().await.unwrap();
    assert_eq!(
        buyer.wallet().await.unwrap().balance_int().await.unwrap(),
        0
    );
    let mut message = None;
    let mut code = None;
    let scenario: Result<(), ScenarioError> = async {
        message = Some(buyer.wallet().await?.uuid());
        code = Some(456);
        buyer.deposit(456).await?;
        Ok(())
    }
    .await;
    fixtures.finish().unwrap();
    let error = expect_unknown(scenario.unwrap_err());
    if let Some(message) = message {
        assert!(error.message().contains(&message));
    }
    if let Some(code) = code {
        assert_eq!(error.code(), code.to_string());
    }
}

#[laravel::test(app=crate::support::events::create_date_listener_app)]
async fn test_balance_updated_throw_date_listener(_app: laravel::Application) {
    let fixtures = crate::support::fixture_inputs::begin_case(
        "Bavix\\Wallet\\Test\\Units\\Domain\\EventTest::test_balance_updated_throw_date_listener",
    )
    .await
    .unwrap();
    let buyer = fixtures.buyer().await.unwrap();
    assert_eq!(
        buyer.wallet().await.unwrap().balance_int().await.unwrap(),
        0
    );
    let scenario: Result<(), ScenarioError> = async {
        buyer.deposit(789).await?;
        Ok(())
    }
    .await;
    fixtures.finish().unwrap();
    let error = expect_unknown(scenario.unwrap_err());
    assert_eq!(error.code(), "789");
}

#[laravel::test(app=crate::support::events::create_wallet_listener_app)]
async fn test_wallet_created_throw_listener(_app: laravel::Application) {
    let fixtures = crate::support::fixture_inputs::begin_case(
        "Bavix\\Wallet\\Test\\Units\\Domain\\EventTest::test_wallet_created_throw_listener",
    )
    .await
    .unwrap();
    let buyer = fixtures.buyer().await.unwrap();
    let uuid_factory = laravel::resolve::<dyn jwallet::identifier::IdentifierFactoryService>()
        .await
        .unwrap();
    buyer
        .wallet()
        .await
        .unwrap()
        .set_uuid(uuid_factory.generate().unwrap())
        .unwrap();
    let holder_type = buyer.holder_ref().kind.clone();
    let uuid = buyer.wallet().await.unwrap().uuid();
    let created_at = atom(
        &laravel::resolve::<dyn jwallet::clock::ClockService>()
            .await
            .unwrap()
            .now()
            .unwrap(),
    );
    let message = hash(&format!("{holder_type}{uuid}{created_at}"));
    let scenario: Result<(), ScenarioError> = async {
        buyer.withdraw(0).await?;
        Ok(())
    }
    .await;
    fixtures.finish().unwrap();
    let error = expect_unknown(scenario.unwrap_err());
    assert!(error.message().contains(&message));
}

#[laravel::test(app=crate::support::events::create_wallet_listener_app)]
async fn test_multi_wallet_created_throw_listener(_app: laravel::Application) {
    let fixtures = crate::support::fixture_inputs::begin_case(
        "Bavix\\Wallet\\Test\\Units\\Domain\\EventTest::test_multi_wallet_created_throw_listener",
    )
    .await
    .unwrap();
    let user = fixtures.user_multi().await.unwrap();
    let uuid_factory = laravel::resolve::<dyn jwallet::identifier::IdentifierFactoryService>()
        .await
        .unwrap();
    let uuid = uuid_factory.generate().unwrap();
    let holder_type = user.holder_ref().kind.clone();
    let created_at = atom(
        &laravel::resolve::<dyn jwallet::clock::ClockService>()
            .await
            .unwrap()
            .now()
            .unwrap(),
    );
    let message = hash(&format!("{holder_type}{uuid}{created_at}"));
    let scenario: Result<(), ScenarioError> = async {
        user.create_wallet(vec![
            ("uuid".into(), jwallet::records::AttributeValue::Text(uuid)),
            (
                "name".into(),
                jwallet::records::AttributeValue::Text("test".into()),
            ),
        ])
        .await?;
        Ok(())
    }
    .await;
    fixtures.finish().unwrap();
    let error = expect_unknown(scenario.unwrap_err());
    assert!(error.message().contains(&message));
}

#[laravel::test(app=crate::support::events::create_id_listener_app)]
async fn test_balance_not_changed(_app: laravel::Application) {
    let fixtures = crate::support::fixture_inputs::begin_case(
        "Bavix\\Wallet\\Test\\Units\\Domain\\EventTest::test_balance_not_changed",
    )
    .await
    .unwrap();
    let buyer = fixtures.buyer().await.unwrap();
    assert_eq!(
        buyer.wallet().await.unwrap().balance_int().await.unwrap(),
        0
    );
    require_transaction(&buyer.deposit(0).await.unwrap());
    require_transaction(&buyer.withdraw(0).await.unwrap());
    laravel::resolve::<jwallet::database::DatabaseService>()
        .await
        .unwrap()
        .transaction(async || {
            let transaction = buyer.deposit(100).await?;
            require_transaction(&transaction);
            assert_eq!(transaction.amount_int(), 100);
            let transaction = buyer.withdraw(100).await?;
            require_transaction(&transaction);
            assert_eq!(transaction.amount_int(), -100);
            Ok(())
        })
        .await
        .unwrap();
    assert_eq!(buyer.balance_int().await.unwrap(), 0);
    assert_eq!(
        buyer
            .transactions()
            .await
            .unwrap()
            .get()
            .await
            .unwrap()
            .len(),
        4
    );
    fixtures.finish().unwrap();
}

#[laravel::test(app=crate::support::events::create_transaction_listener_app)]
async fn test_transaction_created_throw_listener(_app: laravel::Application) {
    let fixtures = crate::support::fixture_inputs::begin_case(
        "Bavix\\Wallet\\Test\\Units\\Domain\\EventTest::test_transaction_created_throw_listener",
    )
    .await
    .unwrap();
    let buyer = fixtures.buyer().await.unwrap();
    assert_eq!(
        buyer.wallet().await.unwrap().balance_int().await.unwrap(),
        0
    );
    let created_at = atom(
        &laravel::resolve::<dyn jwallet::clock::ClockService>()
            .await
            .unwrap()
            .now()
            .unwrap(),
    );
    let message = hash(&format!("deposit{created_at}"));
    let scenario: Result<(), ScenarioError> = async {
        buyer.deposit(100).await?;
        Ok(())
    }
    .await;
    fixtures.finish().unwrap();
    let error = expect_unknown(scenario.unwrap_err());
    assert!(error.message().contains(&message));
}

fn sort_php_native_ids(ids: &mut [Option<jwallet::state::WalletKey>]) {
    ids.sort_by_key(|key| match key {
        None => 0,
        Some(jwallet::state::WalletKey::Integer(key)) => *key,
        Some(jwallet::state::WalletKey::Text(_)) => {
            panic!("source transaction IDs have native integer casts")
        }
    });
}
#[laravel::test(app=crate::support::events::create_transaction_recording_app)]
async fn test_transaction_created_multi_listener(_app: laravel::Application) {
    use super::commerce_support as commerce;
    use jwallet::{cart::Cart, product::Product, purchase::PurchaseService};
    let fixtures = crate::support::fixture_inputs::begin_case(
        "Bavix\\Wallet\\Test\\Units\\Domain\\EventTest::test_transaction_created_multi_listener",
    )
    .await
    .unwrap();
    let recorder = laravel::resolve::<crate::support::events::TransactionRecorder>()
        .await
        .unwrap();
    let buyer = fixtures.buyer().await.unwrap();
    assert_eq!(
        buyer.wallet().await.unwrap().balance_int().await.unwrap(),
        0
    );
    let mut products = Vec::new();
    for _ in 0..10 {
        products.push(fixtures.item(Some(1), None).await.unwrap());
    }
    let cart = laravel::resolve::<Cart<'static>>()
        .await
        .unwrap()
        .with_items(
            products
                .iter()
                .map(|product| product as &dyn Product)
                .collect(),
        )
        .unwrap();
    for product in cart.get_items().unwrap() {
        assert_eq!(commerce::balance_int(product).await.unwrap(), 0);
    }
    assert_eq!(
        buyer.balance().await.unwrap(),
        buyer.wallet().await.unwrap().balance().await.unwrap()
    );
    let deposit_transaction = buyer
        .deposit(cart.get_total(&buyer).await.unwrap())
        .await
        .unwrap();
    require_transaction(&deposit_transaction);
    assert_eq!(
        buyer.balance().await.unwrap(),
        buyer.wallet().await.unwrap().balance().await.unwrap()
    );
    let transfers = commerce::pay_cart(&buyer, &cart).await.unwrap();
    assert_eq!(i64::try_from(transfers.len()).unwrap(), cart.count());
    assert!(
        !laravel::resolve::<PurchaseService>()
            .await
            .unwrap()
            .already(&buyer, &cart.get_basket_dto().unwrap(), false)
            .await
            .unwrap()
            .is_empty()
    );
    assert_eq!(buyer.balance_int().await.unwrap(), 0);
    let mut result_ids = vec![deposit_transaction.key()];
    let mut value_ids: Vec<Option<jwallet::state::WalletKey>> = recorder
        .ids_for(buyer.wallet().await.unwrap().key().as_ref())
        .into_iter()
        .map(|id| Some(jwallet::state::WalletKey::Integer(id)))
        .collect();
    for (_, transfer) in &transfers {
        result_ids.push(
            transfer
                .withdraw()
                .await
                .unwrap()
                .expect("source withdraw relation")
                .key(),
        );
        assert_eq!(
            recorder.count_for(
                transfer
                    .deposit()
                    .await
                    .unwrap()
                    .expect("source deposit relation")
                    .wallet_key()
                    .as_ref()
            ),
            1
        );
    }
    sort_php_native_ids(&mut value_ids);
    sort_php_native_ids(&mut result_ids);
    assert_eq!(
        recorder
            .counts()
            .iter()
            .map(|(_, count)| *count)
            .sum::<i64>(),
        1 + 20
    );
    assert_eq!(
        recorder.count_for(buyer.wallet().await.unwrap().key().as_ref()),
        1 + 10
    );
    assert_eq!(result_ids.len(), 1 + 10);
    assert_eq!(value_ids.len(), 1 + 10);
    assert_eq!(value_ids, result_ids);
    fixtures.finish().unwrap();
}
