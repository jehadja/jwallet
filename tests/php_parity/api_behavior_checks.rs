//! Exact constructor timing and the bundled identity exchange contract.
use crate::support::buyers::BuyerFactory;
use jwallet::{
    NumberInput,
    api::{AmountUnit, TransactionCommand, TransferCommand},
    exchange::ExchangeConverter,
    models::{TransactionType, WalletTarget},
    records::AttributeValue,
};

#[laravel::test(app=crate::support::create_app)]
async fn fractional_transaction_command_formats_exactly_and_materializes_before_apply(
    _app: laravel::Application,
) {
    let buyer = BuyerFactory::create().await.unwrap();
    let command = TransactionCommand::fractional(
        TransactionType::Deposit,
        WalletTarget::Holder(&buyer),
        "1.239",
        None,
        true,
        None,
    )
    .await
    .unwrap();
    assert!(matches!(command.amount,NumberInput::Text(ref amount) if amount=="123"));
    assert_eq!(command.unit, AmountUnit::Minor);
    assert!(buyer.wallet().await.unwrap().exists());
    assert_eq!(buyer.balance_int().await.unwrap(), 0);
    assert_eq!(
        buyer.transactions().await.unwrap().count().await.unwrap(),
        0
    );
}
#[laravel::test(app=crate::support::create_app)]
async fn fractional_transfer_command_uses_sender_scale_at_construction(_app: laravel::Application) {
    let from = BuyerFactory::create().await.unwrap();
    let to = BuyerFactory::create().await.unwrap();
    from.wallet()
        .await
        .unwrap()
        .force_fill(vec![("decimal_places".into(), AttributeValue::Integer(3))])
        .unwrap();
    let command = TransferCommand::fractional(
        WalletTarget::Holder(&from),
        WalletTarget::Holder(&to),
        "1.2349",
        None,
    )
    .await
    .unwrap();
    assert!(matches!(command.amount,NumberInput::Text(ref amount) if amount=="1234"));
    assert_eq!(command.unit, AmountUnit::Minor);
    assert!(from.wallet().await.unwrap().exists());
    assert!(!to.wallet().await.unwrap().exists());
}
#[laravel::test(app=crate::support::create_app)]
async fn bundled_exchange_preserves_unbounded_exact_text_amount(_app: laravel::Application) {
    let amount = "123456789012345678901234567890123456789.0012300";
    let exchange = jwallet::exchange::ExchangeService;
    assert_eq!(
        exchange
            .convert_to("USD", "BTC", amount.into())
            .await
            .unwrap(),
        amount
    );
    assert_eq!(
        exchange
            .convert_to("USD", "USD", (-7).into())
            .await
            .unwrap(),
        "-7"
    );
}
