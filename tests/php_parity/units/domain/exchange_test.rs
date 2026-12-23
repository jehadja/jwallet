// Ported from bavix/laravel-wallet (MIT), commit 8d1b74ba3d24e98821fe4391633b7d910a91159a.
// Source: tests/Units/Domain/ExchangeTest.php.
use crate::support::{php_float, php_number_int, user_multi::UserMulti};
use jwallet::{
    NumberInput,
    exchange::{ExchangeConverter, ExchangeService},
    models::WalletTarget,
    records::AttributeValue,
    regulator::RegulatorService,
    state::WalletKey,
    transfer::{Extra, TransferExtra, TransferLegInput, TransferStatus},
};
use serde_json::json;
use std::any::Any;

// Actual locked PHP reflection ancestry, retained in php-model-type-inventory.json.
// The incoming expected class comes from the SUT; the actual native wrapper's type is checked.
fn user_multi_is_instance_of(expected: &str, actual: &dyn Any) -> bool {
    if !actual.is::<UserMulti>() {
        return false;
    }
    let expected = expected.strip_prefix('\\').unwrap_or(expected);
    [
        "Bavix\\Wallet\\Test\\Infra\\Models\\UserMulti",
        "Illuminate\\Database\\Eloquent\\Model",
        "Illuminate\\Contracts\\Support\\Arrayable",
        "ArrayAccess",
        "Illuminate\\Contracts\\Support\\CanBeEscapedWhenCastToString",
        "Illuminate\\Contracts\\Broadcasting\\HasBroadcastChannel",
        "Illuminate\\Contracts\\Support\\Jsonable",
        "JsonSerializable",
        "Illuminate\\Contracts\\Queue\\QueueableEntity",
        "Stringable",
        "Illuminate\\Contracts\\Routing\\UrlRoutable",
        "Bavix\\Wallet\\Interfaces\\Wallet",
        "Bavix\\Wallet\\Interfaces\\WalletFloat",
    ]
    .iter()
    .any(|accepted| accepted.eq_ignore_ascii_case(expected))
}

#[laravel::test(app = crate::support::create_app)]
async fn test_simple(_app: laravel::Application) {
    let fixtures = crate::support::fixture_inputs::begin_case(
        "Bavix\\Wallet\\Test\\Units\\Domain\\ExchangeTest::test_simple",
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
            ("name".into(), AttributeValue::Text("Мои рубли".into())),
            ("slug".into(), AttributeValue::Text("rub".into())),
        ])
        .await
        .unwrap();
    assert_eq!(rub.balance_int().await.unwrap(), 0);
    assert_eq!(usd.balance_int().await.unwrap(), 0);
    rub.deposit(10000, None, true).await.unwrap();
    assert_eq!(rub.balance_int().await.unwrap(), 10000);
    assert_eq!(usd.balance_int().await.unwrap(), 0);
    let transfer = rub
        .exchange(WalletTarget::Wallet(&usd), 10000, None)
        .await
        .unwrap();
    assert_eq!(rub.balance_int().await.unwrap(), 0);
    assert_eq!(usd.balance_int().await.unwrap(), 147);
    assert_eq!(php_float(&usd.balance_float().await.unwrap()), 1.47);
    assert_eq!(php_number_int(transfer.fee()), 0);
    assert_eq!(transfer.status(), TransferStatus::Exchange);
    let transfer = usd
        .exchange(
            WalletTarget::Wallet(&rub),
            usd.balance_int().await.unwrap(),
            None,
        )
        .await
        .unwrap();
    assert_eq!(usd.balance_int().await.unwrap(), 0);
    assert_eq!(rub.balance_int().await.unwrap(), 9938);
    assert_eq!(transfer.status(), TransferStatus::Exchange);
    fixtures.finish().unwrap();
}

#[laravel::test(app = crate::support::create_app)]
async fn test_safe(_app: laravel::Application) {
    let fixtures = crate::support::fixture_inputs::begin_case(
        "Bavix\\Wallet\\Test\\Units\\Domain\\ExchangeTest::test_safe",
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
            ("name".into(), AttributeValue::Text("Мои рубли".into())),
            ("slug".into(), AttributeValue::Text("rub".into())),
        ])
        .await
        .unwrap();
    assert_eq!(rub.balance_int().await.unwrap(), 0);
    assert_eq!(usd.balance_int().await.unwrap(), 0);
    let transfer = rub
        .safe_exchange(WalletTarget::Wallet(&usd), 10000, None)
        .await
        .unwrap();
    assert!(transfer.is_none());
    fixtures.finish().unwrap();
}

#[laravel::test(app = crate::support::create_app)]
async fn test_exchange_class(_app: laravel::Application) {
    let fixtures = crate::support::fixture_inputs::begin_case(
        "Bavix\\Wallet\\Test\\Units\\Domain\\ExchangeTest::test_exchange_class",
    )
    .await
    .unwrap();
    let service = laravel::resolve::<ExchangeService>().await.unwrap();
    assert_eq!(
        service
            .convert_to("USD", "EUR", NumberInput::Integer(1))
            .await
            .unwrap(),
        "1"
    );
    assert_eq!(
        service
            .convert_to("USD", "EUR", NumberInput::Integer(5))
            .await
            .unwrap(),
        "5"
    );
    assert_eq!(
        service
            .convert_to("USD", "EUR", NumberInput::Integer(27))
            .await
            .unwrap(),
        "27"
    );
    fixtures.finish().unwrap();
}

#[laravel::test(app = crate::support::create_app)]
async fn test_rate(_app: laravel::Application) {
    let fixtures = crate::support::fixture_inputs::begin_case(
        "Bavix\\Wallet\\Test\\Units\\Domain\\ExchangeTest::test_rate",
    )
    .await
    .unwrap();
    let user = fixtures.user_multi().await.unwrap();
    let usd = user
        .create_wallet(vec![
            ("name".into(), AttributeValue::Text("Dollar USA".into())),
            ("slug".into(), AttributeValue::Text("my-usd".into())),
            (
                "meta".into(),
                AttributeValue::Json(json!({ "currency": "USD" })),
            ),
        ])
        .await
        .unwrap();
    assert_eq!(usd.slug(), "my-usd");
    assert_eq!(usd.currency(), "USD");
    assert_eq!(usd.holder_key(), Some(WalletKey::Integer(user.key())));
    assert!(user_multi_is_instance_of(&usd.holder_type(), &user));
    let rub = user
        .create_wallet(vec![("name".into(), AttributeValue::Text("RUB".into()))])
        .await
        .unwrap();
    assert_eq!(rub.slug(), "rub");
    assert_eq!(rub.currency(), "RUB");
    assert_eq!(rub.holder_key(), Some(WalletKey::Integer(user.key())));
    assert!(user_multi_is_instance_of(&rub.holder_type(), &user));
    let super_wallet = user
        .create_wallet(vec![(
            "name".into(),
            AttributeValue::Text("Super Wallet".into()),
        )])
        .await
        .unwrap();
    // Independent results of the source Str::slug/Str::upper calls on the literal input.
    assert_eq!(super_wallet.slug(), "super-wallet");
    assert_eq!(super_wallet.currency(), "SUPER-WALLET");
    assert_eq!(
        super_wallet.holder_key(),
        Some(WalletKey::Integer(user.key()))
    );
    assert!(user_multi_is_instance_of(
        &super_wallet.holder_type(),
        &user
    ));
    let rate = laravel::resolve::<dyn ExchangeConverter>()
        .await
        .unwrap()
        .convert_to(&usd.currency(), &rub.currency(), NumberInput::Integer(1000))
        .await
        .unwrap();
    assert_eq!(php_float(&rate), 67610.0);
    fixtures.finish().unwrap();
}

#[laravel::test(app = crate::support::create_app)]
async fn test_exchange(_app: laravel::Application) {
    let fixtures = crate::support::fixture_inputs::begin_case(
        "Bavix\\Wallet\\Test\\Units\\Domain\\ExchangeTest::test_exchange",
    )
    .await
    .unwrap();
    let rate = laravel::resolve::<dyn ExchangeConverter>()
        .await
        .unwrap()
        .convert_to("USD", "RUB", NumberInput::Integer(1))
        .await
        .unwrap();
    assert_eq!(php_float(&rate), 67.61);
    let rate = laravel::resolve::<dyn ExchangeConverter>()
        .await
        .unwrap()
        .convert_to("RUB", "USD", NumberInput::Integer(1))
        .await
        .unwrap();
    assert_eq!(php_float(&rate), 1.0 / 67.61);
    fixtures.finish().unwrap();
}

#[laravel::test(app = crate::support::exchange::create_usd_btc_app)]
async fn test_exchange_usd_to_btc(_app: laravel::Application) {
    let fixtures = crate::support::fixture_inputs::begin_case(
        "Bavix\\Wallet\\Test\\Units\\Domain\\ExchangeTest::test_exchange_usd_to_btc",
    )
    .await
    .unwrap();
    let rate = php_float(
        &laravel::resolve::<dyn ExchangeConverter>()
            .await
            .unwrap()
            .convert_to("USD", "BTC", NumberInput::Integer(1))
            .await
            .unwrap(),
    );
    assert_eq!(rate, 0.004636);
    let user = fixtures.user_multi().await.unwrap();
    let usd = user
        .create_wallet(vec![
            ("name".into(), AttributeValue::Text("Dollar USA".into())),
            ("slug".into(), AttributeValue::Text("my-usd".into())),
            ("decimal_places".into(), AttributeValue::Integer(8)),
            (
                "meta".into(),
                AttributeValue::Json(json!({ "currency": "USD" })),
            ),
        ])
        .await
        .unwrap();
    let btc = user
        .create_wallet(vec![
            ("name".into(), AttributeValue::Text("Bitcoin".into())),
            ("slug".into(), AttributeValue::Text("my-btc".into())),
            ("decimal_places".into(), AttributeValue::Integer(8)),
            (
                "meta".into(),
                AttributeValue::Json(json!({ "currency": "BTC" })),
            ),
        ])
        .await
        .unwrap();
    usd.deposit_float(100.0, None, true).await.unwrap();
    assert_eq!(usd.balance_float_num().await.unwrap(), 100.0);
    assert_eq!(usd.balance_int().await.unwrap(), 10000000000);
    usd.exchange(
        WalletTarget::Wallet(&btc),
        10000000000_i64,
        Some(TransferExtra::Options(Box::new(Extra {
            deposit: Some(TransferLegInput::Metadata(
                json!({ "amountFloat": 100.0 * rate }),
            )),
            withdraw: Some(TransferLegInput::Metadata(json!({ "amountFloat": -100.0 }))),
            uuid: None,
            extra: None,
        }))),
    )
    .await
    .unwrap();
    let regulator_service = laravel::resolve::<RegulatorService>().await.unwrap();
    regulator_service.forget(&usd).await.unwrap();
    regulator_service.forget(&btc).await.unwrap();
    usd.refresh().await.unwrap();
    btc.refresh().await.unwrap();
    assert_eq!(usd.balance_int().await.unwrap(), 0);
    assert_eq!(btc.balance_float_num().await.unwrap(), 100.0 * rate);
    fixtures.finish().unwrap();
}
