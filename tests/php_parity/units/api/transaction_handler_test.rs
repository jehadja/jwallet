// Ported from bavix/laravel-wallet (MIT), commit 8d1b74ba3d24e98821fe4391633b7d910a91159a.
// Source: tests/Units/Api/TransactionHandlerTest.php.

use jwallet::api::{AmountUnit, TransactionCommand, TransactionQueryHandler};
use jwallet::models::{TransactionType, WalletTarget};

#[laravel::test(app = crate::support::create_app)]
async fn test_wallet_not_exists(_app: laravel::Application) {
    let fixtures = crate::support::fixture_inputs::begin_case(
        "Bavix\\Wallet\\Test\\Units\\Api\\TransactionHandlerTest::test_wallet_not_exists",
    )
    .await
    .unwrap();
    let transaction_handler = laravel::resolve::<TransactionQueryHandler>().await.unwrap();
    let buyer = fixtures.buyer().await.unwrap();
    assert!(!buyer.relation_loaded("wallet").await.unwrap());
    assert!(!buyer.wallet().await.unwrap().exists());
    // Raw and fractional query classes map explicitly to AmountUnit, not an amount cast.
    let transactions = transaction_handler
        .apply(vec![
            TransactionCommand {
                kind: TransactionType::Deposit,
                target: WalletTarget::Holder(&buyer),
                amount: 101.into(),
                unit: AmountUnit::Minor,
                meta: None,
                confirmed: true,
                uuid: None,
            },
            TransactionCommand {
                kind: TransactionType::Deposit,
                target: WalletTarget::Holder(&buyer),
                amount: 100.into(),
                unit: AmountUnit::Minor,
                meta: None,
                confirmed: true,
                uuid: None,
            },
            TransactionCommand {
                kind: TransactionType::Deposit,
                target: WalletTarget::Holder(&buyer),
                amount: 100.into(),
                unit: AmountUnit::Minor,
                meta: None,
                confirmed: true,
                uuid: None,
            },
            TransactionCommand {
                kind: TransactionType::Deposit,
                target: WalletTarget::Holder(&buyer),
                amount: 100.into(),
                unit: AmountUnit::Minor,
                meta: None,
                confirmed: true,
                uuid: None,
            },
            TransactionCommand {
                kind: TransactionType::Withdraw,
                target: WalletTarget::Holder(&buyer),
                amount: 400.into(),
                unit: AmountUnit::Minor,
                meta: None,
                confirmed: true,
                uuid: None,
            },
            TransactionCommand::fractional(
                TransactionType::Deposit,
                WalletTarget::Holder(&buyer),
                2.00,
                None,
                true,
                None,
            )
            .await
            .unwrap(),
            TransactionCommand::fractional(
                TransactionType::Withdraw,
                WalletTarget::Holder(&buyer),
                2.00,
                None,
                true,
                None,
            )
            .await
            .unwrap(),
        ])
        .await
        .unwrap();
    assert_eq!(buyer.balance_int().await.unwrap(), 1);
    assert_eq!(transactions.len(), 7);
    assert_eq!(
        transactions
            .iter()
            .filter(|(_, transaction)| transaction.transaction_type() == TransactionType::Deposit)
            .count(),
        5
    );
    assert_eq!(
        transactions
            .iter()
            .filter(|(_, transaction)| transaction.transaction_type() == TransactionType::Withdraw)
            .count(),
        2
    );
    fixtures.finish().unwrap();
}
