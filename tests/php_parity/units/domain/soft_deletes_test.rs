// Ported from bavix/laravel-wallet (MIT), commit 8d1b74ba3d24e98821fe4391633b7d910a91159a.
// Source: tests/Units/Domain/SoftDeletesTest.php.
use crate::support::buyers::Buyer;
fn require_transfer(_: &std::sync::Arc<jwallet::models::Transfer>) {}

#[laravel::test(app=crate::support::create_app)]
async fn test_default_wallet_soft_delete(_app: laravel::Application) {
    let fixtures = crate::support::fixture_inputs::begin_case(
        "Bavix\\Wallet\\Test\\Units\\Domain\\SoftDeletesTest::test_default_wallet_soft_delete",
    )
    .await
    .unwrap();
    let buyer = fixtures.buyer().await.unwrap();
    assert!(!buyer.relation_loaded("wallet").await.unwrap());
    assert!(!buyer.wallet().await.unwrap().exists());
    buyer.deposit(1).await.unwrap();
    let old_wallet = buyer.wallet().await.unwrap();
    assert!(buyer.wallet().await.unwrap().exists());
    assert!(buyer.wallet().await.unwrap().delete().await.unwrap());
    assert!(buyer.wallet().await.unwrap().deleted_at().is_some());
    let buyer = Buyer::find(buyer.key()).await.unwrap().unwrap();
    buyer.deposit(2).await.unwrap();
    assert_eq!(buyer.wallet().await.unwrap().key(), old_wallet.key());
    assert_eq!(old_wallet.balance_int().await.unwrap(), 3);
    assert_eq!(buyer.balance_int().await.unwrap(), 3);
    fixtures.finish().unwrap();
}

#[laravel::test(app=crate::support::create_app)]
async fn test_default_wallet_force_delete(_app: laravel::Application) {
    let fixtures = crate::support::fixture_inputs::begin_case(
        "Bavix\\Wallet\\Test\\Units\\Domain\\SoftDeletesTest::test_default_wallet_force_delete",
    )
    .await
    .unwrap();
    let buyer = fixtures.buyer().await.unwrap();
    assert!(!buyer.relation_loaded("wallet").await.unwrap());
    assert!(!buyer.wallet().await.unwrap().exists());
    buyer.deposit(1).await.unwrap();
    let old_wallet = buyer.wallet().await.unwrap();
    assert!(buyer.wallet().await.unwrap().exists());
    assert!(buyer.wallet().await.unwrap().force_delete().await.unwrap());
    assert!(!buyer.wallet().await.unwrap().exists());
    let buyer = Buyer::find(buyer.key()).await.unwrap().unwrap();
    buyer.deposit(2).await.unwrap();
    assert_ne!(buyer.wallet().await.unwrap().key(), old_wallet.key());
    assert_eq!(old_wallet.balance_int().await.unwrap(), 1);
    assert_eq!(buyer.balance_int().await.unwrap(), 2);
    fixtures.finish().unwrap();
}

#[laravel::test(app=crate::support::create_app)]
async fn test_transaction_delete(_app: laravel::Application) {
    let fixtures = crate::support::fixture_inputs::begin_case(
        "Bavix\\Wallet\\Test\\Units\\Domain\\SoftDeletesTest::test_transaction_delete",
    )
    .await
    .unwrap();
    let buyer = fixtures.buyer().await.unwrap();
    assert!(!buyer.relation_loaded("wallet").await.unwrap());
    assert!(!buyer.wallet().await.unwrap().exists());
    let transaction = buyer.deposit(1).await.unwrap();
    assert!(buyer.wallet().await.unwrap().exists());
    assert_eq!(buyer.balance_int().await.unwrap(), 1);
    assert!(transaction.delete().await.unwrap());
    assert_eq!(buyer.balance_int().await.unwrap(), 0);
    assert!(!transaction.confirmed());
    assert!(transaction.deleted_at().is_some());
    fixtures.finish().unwrap();
}

#[laravel::test(app=crate::support::create_app)]
async fn test_transaction_delete_if_not_confirmed(_app: laravel::Application) {
    let fixtures = crate::support::fixture_inputs::begin_case(
        "Bavix\\Wallet\\Test\\Units\\Domain\\SoftDeletesTest::test_transaction_delete_if_not_confirmed",
    )
    .await
    .unwrap();
    let buyer = fixtures.buyer().await.unwrap();
    assert!(!buyer.relation_loaded("wallet").await.unwrap());
    assert!(!buyer.wallet().await.unwrap().exists());
    let transaction = buyer.deposit(1).await.unwrap();
    assert!(buyer.wallet().await.unwrap().exists());
    assert_eq!(buyer.balance_int().await.unwrap(), 1);
    assert!(
        buyer
            .wallet()
            .await
            .unwrap()
            .reset_confirm(&transaction)
            .await
            .unwrap()
    );
    assert_eq!(buyer.balance_int().await.unwrap(), 0);
    assert!(transaction.delete().await.unwrap());
    fixtures.finish().unwrap();
}

#[laravel::test(app=crate::support::create_app)]
async fn test_transfer_delete(_app: laravel::Application) {
    let fixtures = crate::support::fixture_inputs::begin_case(
        "Bavix\\Wallet\\Test\\Units\\Domain\\SoftDeletesTest::test_transfer_delete",
    )
    .await
    .unwrap();
    let user1 = fixtures.buyer().await.unwrap();
    let user2 = fixtures.buyer().await.unwrap();
    assert!(!user1.relation_loaded("wallet").await.unwrap());
    assert!(!user1.wallet().await.unwrap().exists());
    assert!(!user2.relation_loaded("wallet").await.unwrap());
    assert!(!user2.wallet().await.unwrap().exists());
    let transfer = user1.force_transfer(&user2, 100).await.unwrap();
    require_transfer(&transfer);
    assert_eq!(
        transfer
            .deposit()
            .await
            .unwrap()
            .expect("source dereferences actual related transaction")
            .amount_int(),
        100
    );
    assert_eq!(
        transfer
            .withdraw()
            .await
            .unwrap()
            .expect("source dereferences actual related transaction")
            .amount_int(),
        -100
    );
    assert_eq!(user1.balance_int().await.unwrap(), -100);
    assert_eq!(user2.balance_int().await.unwrap(), 100);
    assert!(
        transfer
            .deposit()
            .await
            .unwrap()
            .expect("source dereferences actual related transaction")
            .confirmed()
    );
    assert!(
        transfer
            .withdraw()
            .await
            .unwrap()
            .expect("source dereferences actual related transaction")
            .confirmed()
    );
    assert!(transfer.delete().await.unwrap());
    assert_eq!(user1.balance_int().await.unwrap(), 0);
    assert_eq!(user2.balance_int().await.unwrap(), 0);
    assert!(
        !transfer
            .deposit()
            .await
            .unwrap()
            .expect("source dereferences actual related transaction")
            .confirmed()
    );
    assert!(
        !transfer
            .withdraw()
            .await
            .unwrap()
            .expect("source dereferences actual related transaction")
            .confirmed()
    );
    fixtures.finish().unwrap();
}

#[laravel::test(app=crate::support::create_app)]
async fn test_transfer_delete_if_not_confirmed(_app: laravel::Application) {
    let fixtures = crate::support::fixture_inputs::begin_case(
        "Bavix\\Wallet\\Test\\Units\\Domain\\SoftDeletesTest::test_transfer_delete_if_not_confirmed",
    )
    .await
    .unwrap();
    let user1 = fixtures.buyer().await.unwrap();
    let user2 = fixtures.buyer().await.unwrap();
    assert!(!user1.relation_loaded("wallet").await.unwrap());
    assert!(!user1.wallet().await.unwrap().exists());
    assert!(!user2.relation_loaded("wallet").await.unwrap());
    assert!(!user2.wallet().await.unwrap().exists());
    let transfer = user1.force_transfer(&user2, 100).await.unwrap();
    require_transfer(&transfer);
    assert_eq!(
        transfer
            .deposit()
            .await
            .unwrap()
            .expect("source dereferences actual related transaction")
            .amount_int(),
        100
    );
    assert_eq!(
        transfer
            .withdraw()
            .await
            .unwrap()
            .expect("source dereferences actual related transaction")
            .amount_int(),
        -100
    );
    assert_eq!(user1.balance_int().await.unwrap(), -100);
    assert_eq!(user2.balance_int().await.unwrap(), 100);
    assert!(
        transfer
            .deposit()
            .await
            .unwrap()
            .expect("source dereferences actual related transaction")
            .confirmed()
    );
    assert!(
        transfer
            .withdraw()
            .await
            .unwrap()
            .expect("source dereferences actual related transaction")
            .confirmed()
    );
    assert!(
        user1
            .wallet()
            .await
            .unwrap()
            .reset_confirm(
                transfer
                    .withdraw()
                    .await
                    .unwrap()
                    .expect("source dereferences actual related transaction")
                    .as_ref()
            )
            .await
            .unwrap()
    );
    assert!(transfer.delete().await.unwrap());
    fixtures.finish().unwrap();
}
