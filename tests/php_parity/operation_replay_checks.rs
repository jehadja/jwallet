use crate::support::users::UserFactory;
use jwallet::{
    Error,
    models::{Transfer, Wallet},
    wallet::WalletService,
};
use laravel::str::Uuid;
use std::sync::Arc;

async fn post(
    sender: &Wallet,
    receiver: &Wallet,
    amount: i64,
    key: Uuid,
) -> Result<Arc<Transfer>, Error> {
    let service = laravel::resolve::<WalletService>().await.unwrap();
    service
        .transfer_once(
            sender,
            receiver,
            amount,
            key,
            Some(serde_json::json!({"order":"A100"})),
        )
        .await
}

#[laravel::test(app=crate::support::create_app)]
async fn same_operation_replays_original_even_after_funds_are_spent(_app: laravel::Application) {
    let buyer = UserFactory::create().await.unwrap();
    let seller = UserFactory::create().await.unwrap();
    buyer.deposit(100).await.unwrap();
    seller.deposit(1).await.unwrap();
    let sender = buyer.wallet().await.unwrap();
    let receiver = seller.wallet().await.unwrap();
    let key = Uuid::from_u128(0x12345678_1234_4123_8123_123456789011);
    let first = post(&sender, &receiver, 80, key).await.unwrap();
    assert_eq!(first.uuid(), key.to_string());
    let replay = post(&sender, &receiver, 80, key).await.unwrap();
    assert_eq!(first.key(), replay.key());
    assert!(post(&sender, &receiver, 10, key).await.is_err());
    assert!(post(&receiver, &sender, 10, key).await.is_err());
    assert_eq!(buyer.balance_int().await.unwrap(), 20);
    assert_eq!(seller.balance_int().await.unwrap(), 81);
    assert_eq!(
        buyer.transactions().await.unwrap().count().await.unwrap(),
        2
    );
    assert_eq!(
        seller.transactions().await.unwrap().count().await.unwrap(),
        2
    );
}
