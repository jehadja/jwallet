// Ported from bavix/laravel-wallet (MIT), commit 8d1b74ba3d24e98821fe4391633b7d910a91159a.
// Source: tests/Units/Domain/SilentlyDiscardingTest.php; each isolated host owns policy state.

use jwallet::records::{AttributeAssignmentPolicy, AttributeValue};
use std::sync::Arc;
// Source tearDown resets policy even when an assertion unwinds.
struct PolicyReset<'a>(&'a AttributeAssignmentPolicy);
impl Drop for PolicyReset<'_> {
    fn drop(&mut self) {
        self.0.set_prevent_silent_discard(false);
    }
}
fn require_transaction(_: &Arc<jwallet::models::Transaction>) {}
fn require_transfer(_: &Arc<jwallet::models::Transfer>) {}

#[laravel::test(app=crate::support::create_app)]
async fn test_deposit_silently_discarding(_app: laravel::Application) {
    let fixtures = crate::support::fixture_inputs::begin_case(
        "Bavix\\Wallet\\Test\\Units\\Domain\\SilentlyDiscardingTest::test_deposit_silently_discarding",
    )
    .await
    .unwrap();
    let policy = laravel::resolve::<AttributeAssignmentPolicy>()
        .await
        .unwrap();
    policy.set_prevent_silent_discard(true);
    let _policy_reset = PolicyReset(&policy);
    let buyer = fixtures.buyer().await.unwrap();
    assert!(!buyer.relation_loaded("wallet").await.unwrap());
    buyer.deposit(1).await.unwrap();
    assert!(buyer.relation_loaded("wallet").await.unwrap());
    assert!(buyer.wallet().await.unwrap().exists());
    assert_eq!(buyer.balance_int().await.unwrap(), 1);
    fixtures.finish().unwrap();
}
#[laravel::test(app=crate::support::create_app)]
async fn test_transfer_silently_discarding(_app: laravel::Application) {
    let fixtures = crate::support::fixture_inputs::begin_case(
        "Bavix\\Wallet\\Test\\Units\\Domain\\SilentlyDiscardingTest::test_transfer_silently_discarding",
    )
    .await
    .unwrap();
    let policy = laravel::resolve::<AttributeAssignmentPolicy>()
        .await
        .unwrap();
    policy.set_prevent_silent_discard(true);
    let _policy_reset = PolicyReset(&policy);
    let first = fixtures.user().await.unwrap();
    let second = fixtures.user().await.unwrap();
    assert_ne!(first.key(), second.key());
    require_transaction(&first.deposit(1000).await.unwrap());
    assert_eq!(first.balance_int().await.unwrap(), 1000);
    require_transfer(&first.transfer(&second, 500).await.unwrap());
    assert_eq!(first.balance_int().await.unwrap(), 500);
    assert_eq!(second.balance_int().await.unwrap(), 500);
    fixtures.finish().unwrap();
}
#[laravel::test(app=crate::support::events::create_fake_clock_app)]
async fn test_multi_wallet_silently_discarding(_app: laravel::Application) {
    let fixtures = crate::support::fixture_inputs::begin_case(
        "Bavix\\Wallet\\Test\\Units\\Domain\\SilentlyDiscardingTest::test_multi_wallet_silently_discarding",
    )
    .await
    .unwrap();
    let policy = laravel::resolve::<AttributeAssignmentPolicy>()
        .await
        .unwrap();
    policy.set_prevent_silent_discard(true);
    let _policy_reset = PolicyReset(&policy);
    let user = fixtures.user_multi().await.unwrap();
    let date_time = laravel::resolve::<dyn jwallet::clock::ClockService>()
        .await
        .unwrap()
        .now()
        .unwrap();
    let wallet = user
        .create_wallet(vec![
            ("name".into(), AttributeValue::Text("hello".into())),
            (
                "created_at".into(),
                AttributeValue::Integer(date_time.timestamp().as_second()),
            ),
            (
                "updated_at".into(),
                AttributeValue::Integer(date_time.timestamp().as_second()),
            ),
        ])
        .await
        .unwrap();
    assert_eq!(user.loaded_wallets().await.unwrap().len(), 1);
    assert_eq!(
        wallet
            .created_at()
            .expect("source timestamp attribute")
            .timestamp()
            .as_second(),
        date_time.timestamp().as_second()
    );
    assert_eq!(
        wallet
            .updated_at()
            .expect("source timestamp attribute")
            .timestamp()
            .as_second(),
        date_time.timestamp().as_second()
    );
    fixtures.finish().unwrap();
}
