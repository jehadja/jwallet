// Ported from bavix/laravel-wallet (MIT), commit 8d1b74ba3d24e98821fe4391633b7d910a91159a.
// Source: tests/Units/Domain/ExtraTest.php.
use crate::support::{php_array_same, php_float, php_number_int};
use jwallet::{
    models::{Transfer, WalletTarget},
    records::AttributeValue,
    transfer::{Extra, TransferExtra, TransferLegInput, TransferOption, TransferStatus},
};
use serde_json::json;
use std::sync::Arc;
fn require_transfer(_: &Arc<Transfer>) {}

#[laravel::test(app=crate::support::create_app)]
async fn test_extra_transfer_withdraw(_app: laravel::Application) {
    let fixtures = crate::support::fixture_inputs::begin_case(
        "Bavix\\Wallet\\Test\\Units\\Domain\\ExtraTest::test_extra_transfer_withdraw",
    )
    .await
    .unwrap();
    let user1 = fixtures.buyer().await.unwrap();
    let user2 = fixtures.buyer().await.unwrap();
    user1.deposit(1000).await.unwrap();
    assert_eq!(user1.balance_int().await.unwrap(), 1000);
    let transfer = user1
        .transfer_with_extra(
            &user2,
            500,
            Some(TransferExtra::Options(Box::new(Extra {
                deposit: Some(TransferLegInput::Metadata(json!({"type":"extra-deposit"}))),
                withdraw: Some(TransferLegInput::Option(TransferOption {
                    meta: Some(json!({"type":"extra-withdraw"})),
                    confirmed: false,
                    uuid: None,
                })),
                uuid: None,
                extra: Some(json!({"msg":"hello world"})),
            }))),
        )
        .await
        .unwrap();
    assert_eq!(user1.balance_int().await.unwrap(), 1000);
    assert_eq!(user2.balance_int().await.unwrap(), 500);
    require_transfer(&transfer);
    assert!(php_array_same(
        &json!({"type":"extra-deposit"}),
        &transfer
            .deposit()
            .await
            .unwrap()
            .expect("source deposit relation")
            .meta()
            .expect("source nonnull metadata")
    ));
    assert!(php_array_same(
        &json!({"type":"extra-withdraw"}),
        &transfer
            .withdraw()
            .await
            .unwrap()
            .expect("source withdraw relation")
            .meta()
            .expect("source nonnull metadata")
    ));
    assert!(php_array_same(
        &json!({"msg":"hello world"}),
        &transfer.extra().expect("source transfer extra")
    ));
    fixtures.finish().unwrap();
}

#[laravel::test(app=crate::support::create_app)]
async fn test_extra_transfer_uuid_fixed(_app: laravel::Application) {
    let fixtures = crate::support::fixture_inputs::begin_case(
        "Bavix\\Wallet\\Test\\Units\\Domain\\ExtraTest::test_extra_transfer_uuid_fixed",
    )
    .await
    .unwrap();
    let user1 = fixtures.buyer().await.unwrap();
    let user2 = fixtures.buyer().await.unwrap();
    user1.deposit(1000).await.unwrap();
    assert_eq!(user1.balance_int().await.unwrap(), 1000);
    let factory = laravel::resolve::<dyn jwallet::identifier::IdentifierFactoryService>()
        .await
        .unwrap();
    let deposit_uuid = factory.generate().unwrap();
    let withdraw_uuid = factory.generate().unwrap();
    let transfer_uuid = factory.generate().unwrap();
    let transfer = user1
        .transfer_with_extra(
            &user2,
            500,
            Some(TransferExtra::Options(Box::new(Extra {
                deposit: Some(TransferLegInput::Option(TransferOption {
                    meta: Some(json!({"type":"extra-deposit"})),
                    confirmed: true,
                    uuid: Some(deposit_uuid.clone()),
                })),
                withdraw: Some(TransferLegInput::Option(TransferOption {
                    meta: Some(json!({"type":"extra-withdraw"})),
                    confirmed: false,
                    uuid: Some(withdraw_uuid.clone()),
                })),
                uuid: Some(transfer_uuid.clone()),
                extra: None,
            }))),
        )
        .await
        .unwrap();
    assert_eq!(user1.balance_int().await.unwrap(), 1000);
    assert_eq!(user2.balance_int().await.unwrap(), 500);
    require_transfer(&transfer);
    assert_eq!(transfer.uuid(), transfer_uuid);
    assert_eq!(
        transfer
            .deposit()
            .await
            .unwrap()
            .expect("source deposit relation")
            .uuid(),
        deposit_uuid
    );
    assert_eq!(
        transfer
            .withdraw()
            .await
            .unwrap()
            .expect("source withdraw relation")
            .uuid(),
        withdraw_uuid
    );
    assert!(php_array_same(
        &json!({"type":"extra-deposit"}),
        &transfer
            .deposit()
            .await
            .unwrap()
            .expect("source deposit relation")
            .meta()
            .expect("source nonnull metadata")
    ));
    assert!(php_array_same(
        &json!({"type":"extra-withdraw"}),
        &transfer
            .withdraw()
            .await
            .unwrap()
            .expect("source withdraw relation")
            .meta()
            .expect("source nonnull metadata")
    ));
    fixtures.finish().unwrap();
}

#[laravel::test(app=crate::support::create_app)]
async fn test_extra_transfer_deposit(_app: laravel::Application) {
    let fixtures = crate::support::fixture_inputs::begin_case(
        "Bavix\\Wallet\\Test\\Units\\Domain\\ExtraTest::test_extra_transfer_deposit",
    )
    .await
    .unwrap();
    let user1 = fixtures.buyer().await.unwrap();
    let user2 = fixtures.buyer().await.unwrap();
    user1.deposit(1000).await.unwrap();
    assert_eq!(user1.balance_int().await.unwrap(), 1000);
    let transfer = user1
        .transfer_with_extra(
            &user2,
            500,
            Some(TransferExtra::Options(Box::new(Extra {
                deposit: Some(TransferLegInput::Option(TransferOption {
                    meta: Some(json!({"type":"extra-deposit"})),
                    confirmed: false,
                    uuid: None,
                })),
                withdraw: Some(TransferLegInput::Metadata(json!({"type":"extra-withdraw"}))),
                uuid: None,
                extra: None,
            }))),
        )
        .await
        .unwrap();
    assert_eq!(user1.balance_int().await.unwrap(), 500);
    assert_eq!(user2.balance_int().await.unwrap(), 0);
    require_transfer(&transfer);
    assert!(php_array_same(
        &json!({"type":"extra-deposit"}),
        &transfer
            .deposit()
            .await
            .unwrap()
            .expect("source deposit relation")
            .meta()
            .expect("source nonnull metadata")
    ));
    assert!(php_array_same(
        &json!({"type":"extra-withdraw"}),
        &transfer
            .withdraw()
            .await
            .unwrap()
            .expect("source withdraw relation")
            .meta()
            .expect("source nonnull metadata")
    ));
    fixtures.finish().unwrap();
}

#[laravel::test(app=crate::support::create_app)]
async fn test_extra_exchange_deposit(_app: laravel::Application) {
    let fixtures = crate::support::fixture_inputs::begin_case(
        "Bavix\\Wallet\\Test\\Units\\Domain\\ExtraTest::test_extra_exchange_deposit",
    )
    .await
    .unwrap();
    let user = fixtures.user_multi().await.unwrap();
    let usd = user
        .create_wallet(vec![
            ("name".into(), AttributeValue::Text("My USD".into())),
            ("slug".into(), AttributeValue::Text("usd".into())),
        ])
        .await
        .unwrap();
    let rub = user
        .create_wallet(vec![
            ("name".into(), AttributeValue::Text("My RUB".into())),
            ("slug".into(), AttributeValue::Text("rub".into())),
        ])
        .await
        .unwrap();
    assert_eq!(rub.balance_int().await.unwrap(), 0);
    assert_eq!(usd.balance_int().await.unwrap(), 0);
    rub.deposit(10_000, None, true).await.unwrap();
    assert_eq!(rub.balance_int().await.unwrap(), 10_000);
    assert_eq!(usd.balance_int().await.unwrap(), 0);
    let transfer = rub
        .exchange(
            WalletTarget::Wallet(&usd),
            10000,
            Some(TransferExtra::Options(Box::new(Extra {
                deposit: Some(TransferLegInput::Metadata(
                    json!({"message":"We credit to the dollar account"}),
                )),
                withdraw: Some(TransferLegInput::Option(TransferOption {
                    meta: Some(json!({"message":"Write off from the ruble account"})),
                    confirmed: false,
                    uuid: None,
                })),
                uuid: None,
                extra: None,
            }))),
        )
        .await
        .unwrap();
    assert_eq!(rub.balance_int().await.unwrap(), 10000);
    assert_eq!(usd.balance_int().await.unwrap(), 147);
    assert_eq!(php_float(&usd.balance_float().await.unwrap()), 1.47);
    assert_eq!(php_number_int(transfer.fee()), 0);
    assert_eq!(transfer.status(), TransferStatus::Exchange);
    assert!(php_array_same(
        &json!({"message":"We credit to the dollar account"}),
        &transfer
            .deposit()
            .await
            .unwrap()
            .expect("source deposit relation")
            .meta()
            .expect("source nonnull metadata")
    ));
    assert!(php_array_same(
        &json!({"message":"Write off from the ruble account"}),
        &transfer
            .withdraw()
            .await
            .unwrap()
            .expect("source withdraw relation")
            .meta()
            .expect("source nonnull metadata")
    ));
    fixtures.finish().unwrap();
}

#[laravel::test(app=crate::support::create_app)]
async fn test_extra_exchange_uuid_fixed(_app: laravel::Application) {
    let fixtures = crate::support::fixture_inputs::begin_case(
        "Bavix\\Wallet\\Test\\Units\\Domain\\ExtraTest::test_extra_exchange_uuid_fixed",
    )
    .await
    .unwrap();
    let user = fixtures.user_multi().await.unwrap();
    let usd = user
        .create_wallet(vec![
            ("name".into(), AttributeValue::Text("My USD".into())),
            ("slug".into(), AttributeValue::Text("usd".into())),
        ])
        .await
        .unwrap();
    let rub = user
        .create_wallet(vec![
            ("name".into(), AttributeValue::Text("My RUB".into())),
            ("slug".into(), AttributeValue::Text("rub".into())),
        ])
        .await
        .unwrap();
    assert_eq!(rub.balance_int().await.unwrap(), 0);
    assert_eq!(usd.balance_int().await.unwrap(), 0);
    rub.deposit(10_000, None, true).await.unwrap();
    assert_eq!(rub.balance_int().await.unwrap(), 10_000);
    assert_eq!(usd.balance_int().await.unwrap(), 0);
    let factory = laravel::resolve::<dyn jwallet::identifier::IdentifierFactoryService>()
        .await
        .unwrap();
    let deposit_uuid = factory.generate().unwrap();
    let withdraw_uuid = factory.generate().unwrap();
    let transfer_uuid = factory.generate().unwrap();
    let transfer = rub
        .exchange(
            WalletTarget::Wallet(&usd),
            10000,
            Some(TransferExtra::Options(Box::new(Extra {
                deposit: Some(TransferLegInput::Option(TransferOption {
                    meta: Some(json!({"message":"We credit to the dollar account"})),
                    confirmed: true,
                    uuid: Some(deposit_uuid.clone()),
                })),
                withdraw: Some(TransferLegInput::Option(TransferOption {
                    meta: Some(json!({"message":"Write off from the ruble account"})),
                    confirmed: false,
                    uuid: Some(withdraw_uuid.clone()),
                })),
                uuid: Some(transfer_uuid.clone()),
                extra: None,
            }))),
        )
        .await
        .unwrap();
    assert_eq!(transfer.uuid(), transfer_uuid);
    assert_eq!(
        transfer
            .deposit()
            .await
            .unwrap()
            .expect("source deposit relation")
            .uuid(),
        deposit_uuid
    );
    assert_eq!(
        transfer
            .withdraw()
            .await
            .unwrap()
            .expect("source withdraw relation")
            .uuid(),
        withdraw_uuid
    );
    assert_eq!(rub.balance_int().await.unwrap(), 10000);
    assert_eq!(usd.balance_int().await.unwrap(), 147);
    assert_eq!(php_float(&usd.balance_float().await.unwrap()), 1.47);
    assert_eq!(php_number_int(transfer.fee()), 0);
    assert_eq!(transfer.status(), TransferStatus::Exchange);
    assert!(php_array_same(
        &json!({"message":"We credit to the dollar account"}),
        &transfer
            .deposit()
            .await
            .unwrap()
            .expect("source deposit relation")
            .meta()
            .expect("source nonnull metadata")
    ));
    assert!(php_array_same(
        &json!({"message":"Write off from the ruble account"}),
        &transfer
            .withdraw()
            .await
            .unwrap()
            .expect("source withdraw relation")
            .meta()
            .expect("source nonnull metadata")
    ));
    fixtures.finish().unwrap();
}

#[laravel::test(app=crate::support::create_app)]
async fn test_extra_exchange_withdraw(_app: laravel::Application) {
    let fixtures = crate::support::fixture_inputs::begin_case(
        "Bavix\\Wallet\\Test\\Units\\Domain\\ExtraTest::test_extra_exchange_withdraw",
    )
    .await
    .unwrap();
    let user = fixtures.user_multi().await.unwrap();
    let usd = user
        .create_wallet(vec![
            ("name".into(), AttributeValue::Text("My USD".into())),
            ("slug".into(), AttributeValue::Text("usd".into())),
        ])
        .await
        .unwrap();
    let rub = user
        .create_wallet(vec![
            ("name".into(), AttributeValue::Text("My RUB".into())),
            ("slug".into(), AttributeValue::Text("rub".into())),
        ])
        .await
        .unwrap();
    assert_eq!(rub.balance_int().await.unwrap(), 0);
    assert_eq!(usd.balance_int().await.unwrap(), 0);
    rub.deposit(10_000, None, true).await.unwrap();
    assert_eq!(rub.balance_int().await.unwrap(), 10_000);
    assert_eq!(usd.balance_int().await.unwrap(), 0);
    let transfer = rub
        .exchange(
            WalletTarget::Wallet(&usd),
            10000,
            Some(TransferExtra::Options(Box::new(Extra {
                deposit: Some(TransferLegInput::Option(TransferOption {
                    meta: Some(json!({"message":"We credit to the dollar account"})),
                    confirmed: false,
                    uuid: None,
                })),
                withdraw: Some(TransferLegInput::Metadata(
                    json!({"message":"Write off from the ruble account"}),
                )),
                uuid: None,
                extra: None,
            }))),
        )
        .await
        .unwrap();
    assert_eq!(rub.balance_int().await.unwrap(), 0);
    assert_eq!(usd.balance_int().await.unwrap(), 0);
    assert_eq!(php_number_int(transfer.fee()), 0);
    assert_eq!(transfer.status(), TransferStatus::Exchange);
    assert!(php_array_same(
        &json!({"message":"We credit to the dollar account"}),
        &transfer
            .deposit()
            .await
            .unwrap()
            .expect("source deposit relation")
            .meta()
            .expect("source nonnull metadata")
    ));
    assert!(php_array_same(
        &json!({"message":"Write off from the ruble account"}),
        &transfer
            .withdraw()
            .await
            .unwrap()
            .expect("source withdraw relation")
            .meta()
            .expect("source nonnull metadata")
    ));
    fixtures.finish().unwrap();
}

#[laravel::test(app=crate::support::create_app)]
async fn test_pending_balances(_app: laravel::Application) {
    let fixtures = crate::support::fixture_inputs::begin_case(
        "Bavix\\Wallet\\Test\\Units\\Domain\\ExtraTest::test_pending_balances",
    )
    .await
    .unwrap();
    let user1 = fixtures.buyer().await.unwrap();
    let user2 = fixtures.buyer().await.unwrap();
    user1.deposit(1000).await.unwrap();
    assert_eq!(user1.balance_int().await.unwrap(), 1000);
    assert_eq!(user2.balance_int().await.unwrap(), 0);
    let transfer = user1
        .transfer_with_extra(
            &user2,
            500,
            Some(TransferExtra::Options(Box::new(Extra {
                deposit: Some(TransferLegInput::Option(TransferOption {
                    meta: None,
                    confirmed: false,
                    uuid: None,
                })),
                withdraw: None,
                uuid: None,
                extra: None,
            }))),
        )
        .await
        .unwrap();
    require_transfer(&transfer);
    assert!(
        transfer
            .withdraw()
            .await
            .unwrap()
            .expect("source withdraw relation")
            .confirmed()
    );
    assert!(
        !transfer
            .deposit()
            .await
            .unwrap()
            .expect("source deposit relation")
            .confirmed()
    );
    assert_eq!(user1.balance_int().await.unwrap(), 500);
    assert_eq!(user2.balance_int().await.unwrap(), 0);
    assert!(
        user2
            .wallet()
            .await
            .unwrap()
            .confirm(
                &transfer
                    .deposit()
                    .await
                    .unwrap()
                    .expect("source deposit relation")
            )
            .await
            .unwrap()
    );
    assert_eq!(user2.balance_int().await.unwrap(), 500);
    fixtures.finish().unwrap();
}
