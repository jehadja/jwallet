// Ported from bavix/laravel-wallet (MIT), commit 8d1b74ba3d24e98821fe4391633b7d910a91159a.
// Source: tests/Units/Api/TransferHandlerTest.php.

use jwallet::api::{AmountUnit, TransferCommand, TransferQueryHandler};
use jwallet::models::WalletTarget;
use jwallet::transfer::{Extra, TransferExtra};

#[laravel::test(app = crate::support::create_app)]
async fn test_wallet_not_exists(_app: laravel::Application) {
    let fixtures = crate::support::fixture_inputs::begin_case(
        "Bavix\\Wallet\\Test\\Units\\Api\\TransferHandlerTest::test_wallet_not_exists",
    )
    .await
    .unwrap();
    let transfer_handler = laravel::resolve::<TransferQueryHandler>().await.unwrap();
    let from = fixtures.buyer().await.unwrap();
    let to = fixtures.buyer().await.unwrap();
    assert!(!from.relation_loaded("wallet").await.unwrap());
    assert!(!from.wallet().await.unwrap().exists());
    assert!(!to.relation_loaded("wallet").await.unwrap());
    assert!(!to.wallet().await.unwrap().exists());
    let transfers = transfer_handler
        .apply(vec![
            TransferCommand {
                from: WalletTarget::Holder(&from),
                to: WalletTarget::Holder(&to),
                amount: 100.into(),
                unit: AmountUnit::Minor,
                extra: Some(TransferExtra::Options(Box::new(Extra {
                    deposit: None,
                    withdraw: None,
                    uuid: Some("598c184c-e6d6-4fc2-9640-c1c7acb38093".to_owned()),
                    extra: Some(serde_json::json!({"type":"first"})),
                }))),
            },
            TransferCommand {
                from: WalletTarget::Holder(&from),
                to: WalletTarget::Holder(&to),
                amount: 100.into(),
                unit: AmountUnit::Minor,
                extra: Some(TransferExtra::Options(Box::new(Extra {
                    deposit: None,
                    withdraw: None,
                    uuid: Some("f303d60d-c2de-45d0-b9ed-e1487429709a".to_owned()),
                    extra: Some(serde_json::json!({"type":"second"})),
                }))),
            },
            TransferCommand {
                from: WalletTarget::Holder(&to),
                to: WalletTarget::Holder(&from),
                amount: 50.into(),
                unit: AmountUnit::Minor,
                extra: Some(TransferExtra::Options(Box::new(Extra {
                    deposit: None,
                    withdraw: None,
                    uuid: Some("7f0175fe-99cc-4058-92c6-157f0da18243".to_owned()),
                    extra: Some(serde_json::json!({"type":"third"})),
                }))),
            },
            TransferCommand::fractional(
                WalletTarget::Holder(&to),
                WalletTarget::Holder(&from),
                0.50,
                Some(TransferExtra::Options(Box::new(Extra {
                    deposit: None,
                    withdraw: None,
                    uuid: Some("1a7326a6-dfdf-4ec8-afc4-cb21cf1f43c6".to_owned()),
                    extra: Some(serde_json::json!({"type":"fourth"})),
                }))),
            )
            .await
            .unwrap(),
        ])
        .await
        .unwrap();
    assert_eq!(from.balance_int().await.unwrap(), -100);
    assert_eq!(to.balance_int().await.unwrap(), 100);
    assert_eq!(transfers.len(), 4);
    let first = &transfers
        .iter()
        .find(|(uuid, _)| uuid == "598c184c-e6d6-4fc2-9640-c1c7acb38093")
        .unwrap()
        .1;
    assert!(crate::support::php_array_same(
        &serde_json::json!({"type":"first"}),
        &first.extra().unwrap()
    ));
    let second = &transfers
        .iter()
        .find(|(uuid, _)| uuid == "f303d60d-c2de-45d0-b9ed-e1487429709a")
        .unwrap()
        .1;
    assert!(crate::support::php_array_same(
        &serde_json::json!({"type":"second"}),
        &second.extra().unwrap()
    ));
    let third = &transfers
        .iter()
        .find(|(uuid, _)| uuid == "7f0175fe-99cc-4058-92c6-157f0da18243")
        .unwrap()
        .1;
    assert!(crate::support::php_array_same(
        &serde_json::json!({"type":"third"}),
        &third.extra().unwrap()
    ));
    let fourth = &transfers
        .iter()
        .find(|(uuid, _)| uuid == "1a7326a6-dfdf-4ec8-afc4-cb21cf1f43c6")
        .unwrap()
        .1;
    assert!(crate::support::php_array_same(
        &serde_json::json!({"type":"fourth"}),
        &fourth.extra().unwrap()
    ));
    fixtures.finish().unwrap();
}
