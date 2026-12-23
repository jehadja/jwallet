// Ported from bavix/laravel-wallet (MIT), commit 8d1b74ba3d24e98821fe4391633b7d910a91159a.
// Source: tests/Units/Domain/TransactionsFilterTest.php.

use jwallet::{
    database::DatabaseService,
    models::{ModelOwner, Transaction, Wallet},
    state::WalletKey,
    transfer::TransferExtra,
};
use laravel::time::{Dates, ToSpan};
use serde_json::json;

#[laravel::test(app=crate::support::create_app)]
async fn test_meta_account(_app: laravel::Application) {
    let fixtures = crate::support::fixture_inputs::begin_case(
        "Bavix\\Wallet\\Test\\Units\\Domain\\TransactionsFilterTest::test_meta_account",
    )
    .await
    .unwrap();
    let buyer = fixtures.buyer().await.unwrap();
    assert!(!buyer.relation_loaded("wallet").await.unwrap());
    buyer.deposit(1000).await.unwrap();
    buyer
        .withdraw_with_options(100, Some(json!({"account":"customers"})), true)
        .await
        .unwrap();
    buyer
        .withdraw_with_options(150, Some(json!({"account":"expenses"})), true)
        .await
        .unwrap();
    buyer
        .deposit_with_options(500, Some(json!({"account":"vendors"})), true)
        .await
        .unwrap();
    assert_eq!(
        buyer.transactions().await.unwrap().count().await.unwrap(),
        4
    );
    let nullable = buyer
        .transactions()
        .await
        .unwrap()
        .where_meta_null()
        .count()
        .await
        .unwrap();
    let customers = buyer
        .transactions()
        .await
        .unwrap()
        .where_meta_text("account", "customers")
        .count()
        .await
        .unwrap();
    let expenses = buyer
        .transactions()
        .await
        .unwrap()
        .where_meta_text("account", "expenses")
        .count()
        .await
        .unwrap();
    let vendors = buyer
        .transactions()
        .await
        .unwrap()
        .where_meta_text("account", "vendors")
        .count()
        .await
        .unwrap();
    assert_eq!(nullable, 1);
    assert_eq!(customers, 1);
    assert_eq!(expenses, 1);
    assert_eq!(vendors, 1);
    let count_by_periods = buyer
        .transactions()
        .await
        .unwrap()
        .where_meta_text_in("account", &["customers", "expenses", "vendors"])
        .where_created_between(laravel::now().minus(7.days()), laravel::now())
        .count()
        .await
        .unwrap();
    assert_eq!(count_by_periods, 3);
    fixtures.finish().unwrap();
}
#[laravel::test(app=crate::support::create_app)]
async fn test_transfer_meta(_app: laravel::Application) {
    let fixtures = crate::support::fixture_inputs::begin_case(
        "Bavix\\Wallet\\Test\\Units\\Domain\\TransactionsFilterTest::test_transfer_meta",
    )
    .await
    .unwrap();
    let buyer1 = fixtures.buyer().await.unwrap();
    let buyer2 = fixtures.buyer().await.unwrap();
    buyer1.deposit(1000).await.unwrap();
    assert_eq!(buyer1.balance_int().await.unwrap(), 1000);
    buyer1
        .transfer_with_extra(
            &buyer2,
            500,
            Some(TransferExtra::Metadata(json!({"type":"credit"}))),
        )
        .await
        .unwrap();
    assert_eq!(buyer1.balance_int().await.unwrap(), 500);
    assert_eq!(buyer2.balance_int().await.unwrap(), 500);
    assert_eq!(
        buyer1.transactions().await.unwrap().count().await.unwrap(),
        2
    );
    assert_eq!(
        buyer2.transactions().await.unwrap().count().await.unwrap(),
        1
    );
    let credits1 = buyer1
        .transactions()
        .await
        .unwrap()
        .where_meta_text("type", "credit")
        .count()
        .await
        .unwrap();
    let credits2 = buyer2
        .transactions()
        .await
        .unwrap()
        .where_meta_text("type", "credit")
        .count()
        .await
        .unwrap();
    assert_eq!(credits1, 1);
    assert_eq!(credits2, 1);
    fixtures.finish().unwrap();
}
#[laravel::test(app=crate::support::create_app)]
async fn test_pagination(_app: laravel::Application) {
    let fixtures = crate::support::fixture_inputs::begin_case(
        "Bavix\\Wallet\\Test\\Units\\Domain\\TransactionsFilterTest::test_pagination",
    )
    .await
    .unwrap();
    let buyer = fixtures.buyer().await.unwrap();
    let db = laravel::resolve::<DatabaseService>().await.unwrap();
    db.transaction(async || {
        for item in 1..=21 {
            buyer.deposit(item).await?;
        }
        Ok(())
    })
    .await
    .unwrap();
    assert_eq!(
        buyer.transactions().await.unwrap().count().await.unwrap(),
        21
    );
    let query = Transaction::with_wallet()
        .where_payable_id(WalletKey::Integer(buyer.key()))
        .where_wallet_id(buyer.wallet().await.unwrap().key())
        .order_created_at_desc();
    let page1 = query.clone().paginate(10, 1).await.unwrap();
    assert_eq!(page1.items().len(), 10);
    assert!(page1.has_more_pages());
    let page2 = query.clone().paginate(10, 2).await.unwrap();
    assert_eq!(page2.items().len(), 10);
    assert!(page2.has_more_pages());
    let page3 = query.clone().paginate(10, 3).await.unwrap();
    assert_eq!(page3.items().len(), 1);
    assert!(!page3.has_more_pages());
    fixtures.finish().unwrap();
}
#[laravel::test(app=crate::support::create_app)]
async fn test_pagination2(_app: laravel::Application) {
    let fixtures = crate::support::fixture_inputs::begin_case(
        "Bavix\\Wallet\\Test\\Units\\Domain\\TransactionsFilterTest::test_pagination2",
    )
    .await
    .unwrap();
    let buyer = fixtures.buyer().await.unwrap();
    let db = laravel::resolve::<DatabaseService>().await.unwrap();
    db.transaction(async || {
        for item in 1..=21 {
            buyer.deposit(item).await?;
        }
        Ok(())
    })
    .await
    .unwrap();
    assert_eq!(
        buyer.transactions().await.unwrap().count().await.unwrap(),
        21
    );
    let wallet_table_name = Wallet::default().get_table();
    let transaction_table_name = Transaction::default().get_table();
    let query = Transaction::query()
        .where_nested(async |query| {
            let query = query
                .where_payable_type(&ModelOwner::holder_ref(&buyer).kind)
                .where_payable_id(WalletKey::Integer(buyer.key()))
                .where_wallet_id(buyer.wallet().await?.key())
                .join(
                    &wallet_table_name,
                    &format!("{transaction_table_name}.wallet_id"),
                    &format!("{wallet_table_name}.id"),
                )
                .select(&[
                    format!("{transaction_table_name}.*"),
                    format!("{wallet_table_name}.name"),
                ]);
            query.get().await?;
            Ok(query)
        })
        .await
        .unwrap()
        .order_created_at_desc();
    let page1 = query.clone().paginate(10, 1).await.unwrap();
    assert_eq!(page1.items().len(), 10);
    assert!(page1.has_more_pages());
    let page2 = query.clone().paginate(10, 2).await.unwrap();
    assert_eq!(page2.items().len(), 10);
    assert!(page2.has_more_pages());
    let page3 = query.clone().paginate(10, 3).await.unwrap();
    assert_eq!(page3.items().len(), 1);
    assert!(!page3.has_more_pages());
    fixtures.finish().unwrap();
}
