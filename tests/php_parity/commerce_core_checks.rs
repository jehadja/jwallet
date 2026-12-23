//! Real SQL commerce contracts; this module stays unregistered until the Product facet is ready.
use crate::support::{
    buyers::BuyerFactory,
    item_policies::ItemTaxFactory,
    items::{ItemFactory, ItemMetaFactory},
};
use jwallet::{
    Error, ErrorKind,
    cart::Cart,
    config::WalletTables,
    models::{Transfer, WalletTarget},
    payment::PaymentService,
    records::AttributeValue,
    state::WalletKey,
    transfer::TransferStatus,
    wallet::WalletService,
};

fn key(value: Option<WalletKey>) -> i64 {
    match value {
        Some(WalletKey::Integer(value)) => value,
        other => panic!("expected the actual persisted integer key, got {other:?}"),
    }
}

fn failure<T>(result: Result<T, Error>) -> Error {
    match result {
        Err(error) => error,
        Ok(_) => panic!("the operation unexpectedly succeeded"),
    }
}

async fn assert_paid(transfer: &Transfer, from: i64, to: i64, withdrawal: &str, deposit: &str) {
    assert_eq!(transfer.status(), TransferStatus::Paid);
    assert_eq!(transfer.from_key(), Some(WalletKey::Integer(from)));
    assert_eq!(transfer.to_key(), Some(WalletKey::Integer(to)));
    let withdrawn = transfer.withdraw().await.unwrap().unwrap();
    let deposited = transfer.deposit().await.unwrap().unwrap();
    assert_eq!(withdrawn.amount(), withdrawal);
    assert_eq!(deposited.amount(), deposit);
    assert!(withdrawn.confirmed());
    assert!(deposited.confirmed());
    assert_ne!(withdrawn.key(), deposited.key());
    let tables = laravel::resolve::<WalletTables>().await.unwrap();
    assert_eq!(
        laravel::db::table(tables.physical(&tables.transfer))
            .filter(laravel::db::col("id").eq(key(transfer.key())))
            .filter(laravel::db::col("deposit_id").eq(key(deposited.key())))
            .filter(laravel::db::col("withdraw_id").eq(key(withdrawn.key())))
            .filter(laravel::db::col("status").eq("paid"))
            .count()
            .await
            .unwrap(),
        1
    );
    assert_eq!(
        laravel::db::table(tables.physical(&tables.purchase))
            .filter(laravel::db::col("transfer_id").eq(key(transfer.key())))
            .filter(laravel::db::col("from_id").eq(from))
            .filter(laravel::db::col("to_id").eq(to))
            .filter(laravel::db::col("status").eq("paid"))
            .count()
            .await
            .unwrap(),
        1
    );
    for transaction in [&withdrawn, &deposited] {
        assert_eq!(
            laravel::db::table(tables.physical(&tables.transaction))
                .filter(laravel::db::col("id").eq(key(transaction.key())))
                .filter(laravel::db::col("amount").eq(transaction.amount()))
                .filter(laravel::db::col("confirmed").eq(true))
                .count()
                .await
                .unwrap(),
            1
        );
    }
}

async fn assert_no_commerce_rows(expected_transactions: u64) {
    let tables = laravel::resolve::<WalletTables>().await.unwrap();
    assert_eq!(
        laravel::db::table(tables.physical(&tables.transaction))
            .count()
            .await
            .unwrap(),
        expected_transactions
    );
    assert_eq!(
        laravel::db::table(tables.physical(&tables.transfer))
            .count()
            .await
            .unwrap(),
        0
    );
    assert_eq!(
        laravel::db::table(tables.physical(&tables.purchase))
            .count()
            .await
            .unwrap(),
        0
    );
}

#[laravel::test(app = crate::support::create_app)]
async fn normal_payment_persists_paid_legs_product_metadata_and_purchase_link(
    _app: laravel::Application,
) {
    let buyer = BuyerFactory::create().await.unwrap();
    assert_eq!(buyer.key(), 1);
    let product = ItemMetaFactory::create("normal purchase", 99, 1)
        .await
        .unwrap();
    buyer.deposit(200).await.unwrap();
    let payment = laravel::resolve::<PaymentService>().await.unwrap();
    let transfer = payment.pay(&buyer, &product, false).await.unwrap();
    assert_eq!(buyer.balance_int().await.unwrap(), 100);
    let service = laravel::resolve::<WalletService>().await.unwrap();
    let receiving = service.wallet_for(&product).await.unwrap();
    assert_eq!(receiving.balance_int().await.unwrap(), 100);
    assert_paid(
        &transfer,
        key(buyer.wallet().await.unwrap().key()),
        key(receiving.key()),
        "-100",
        "100",
    )
    .await;
    let expected_meta = serde_json::json!({"name":"normal purchase", "price":99});
    assert_eq!(
        transfer.deposit().await.unwrap().unwrap().meta(),
        Some(expected_meta.clone())
    );
    assert_eq!(
        transfer.withdraw().await.unwrap().unwrap().meta(),
        Some(expected_meta)
    );
}

#[laravel::test(app = crate::support::create_app)]
async fn unavailable_stock_is_rejected_before_empty_balance_and_safe_payment_absorbs_it(
    _app: laravel::Application,
) {
    let buyer = BuyerFactory::create().await.unwrap();
    let product = ItemFactory::create("out of stock", 99, 0).await.unwrap();
    let payment = laravel::resolve::<PaymentService>().await.unwrap();
    let error = failure(payment.pay(&buyer, &product, false).await);
    assert_eq!(
        (error.kind(), error.code()),
        (ErrorKind::ProductEnded, "32")
    );
    assert!(
        payment
            .safe_pay(&buyer, &product, false)
            .await
            .unwrap()
            .is_none()
    );
    assert_eq!(buyer.balance_int().await.unwrap(), 0);
    assert_no_commerce_rows(0).await;
}

#[laravel::test(app = crate::support::create_app)]
async fn force_payment_skips_funds_but_never_skips_stock(_app: laravel::Application) {
    let buyer = BuyerFactory::create().await.unwrap();
    assert_eq!(buyer.key(), 1);
    let available = ItemFactory::create("available", 99, 1).await.unwrap();
    let unavailable = ItemFactory::create("unavailable", 99, 0).await.unwrap();
    let payment = laravel::resolve::<PaymentService>().await.unwrap();
    let transfer = payment.force_pay(&buyer, &available).await.unwrap();
    assert_eq!(buyer.balance_int().await.unwrap(), -100);
    let receiving = laravel::resolve::<WalletService>()
        .await
        .unwrap()
        .wallet_for(&available)
        .await
        .unwrap();
    assert_eq!(receiving.balance_int().await.unwrap(), 100);
    assert_paid(
        &transfer,
        key(buyer.wallet().await.unwrap().key()),
        key(receiving.key()),
        "-100",
        "100",
    )
    .await;
    let error = failure(payment.force_pay(&buyer, &unavailable).await);
    assert_eq!(
        (error.kind(), error.code()),
        (ErrorKind::ProductEnded, "32")
    );
    assert_eq!(buyer.balance_int().await.unwrap(), -100);
    let tables = laravel::resolve::<WalletTables>().await.unwrap();
    assert_eq!(
        laravel::db::table(tables.physical(&tables.transaction))
            .count()
            .await
            .unwrap(),
        2
    );
    assert_eq!(
        laravel::db::table(tables.physical(&tables.purchase))
            .count()
            .await
            .unwrap(),
        1
    );
}

#[laravel::test(app = crate::support::create_app)]
async fn free_payment_creates_zero_paid_legs_and_still_checks_stock(_app: laravel::Application) {
    let buyer = BuyerFactory::create().await.unwrap();
    let available = ItemFactory::create("ordinary free item", 99, 1)
        .await
        .unwrap();
    let unavailable = ItemFactory::create("unavailable free item", 99, 0)
        .await
        .unwrap();
    let payment = laravel::resolve::<PaymentService>().await.unwrap();
    let transfer = payment.pay_free(&buyer, &available).await.unwrap();
    let receiving = laravel::resolve::<WalletService>()
        .await
        .unwrap()
        .wallet_for(&available)
        .await
        .unwrap();
    assert_eq!(buyer.balance_int().await.unwrap(), 0);
    assert_eq!(receiving.balance_int().await.unwrap(), 0);
    assert_paid(
        &transfer,
        key(buyer.wallet().await.unwrap().key()),
        key(receiving.key()),
        "0",
        "0",
    )
    .await;
    let error = failure(payment.pay_free(&buyer, &unavailable).await);
    assert_eq!(
        (error.kind(), error.code()),
        (ErrorKind::ProductEnded, "32")
    );
}

#[laravel::test(app = crate::support::create_app)]
async fn cart_checks_total_gross_withdrawal_including_fees_before_any_ledger_write(
    _app: laravel::Application,
) {
    let buyer = BuyerFactory::create().await.unwrap();
    let first = ItemTaxFactory::create("first taxable item", 99, 1)
        .await
        .unwrap();
    let second = ItemTaxFactory::create("second taxable item", 99, 1)
        .await
        .unwrap();
    buyer.deposit(205).await.unwrap();
    let cart = laravel::resolve::<Cart<'static>>()
        .await
        .unwrap()
        .with_item(&first, 1, Some(100.into()), None)
        .unwrap()
        .with_item(&second, 1, Some(100.into()), None)
        .unwrap();
    let payment = laravel::resolve::<PaymentService>().await.unwrap();
    // Each 100-unit item adds floor(7.5)=7 in fees: the real gross debit is 214.
    let error = failure(payment.pay_cart(&buyer, &cart, false).await);
    assert_eq!(
        (error.kind(), error.code()),
        (ErrorKind::InsufficientFunds, "16")
    );
    assert_eq!(buyer.balance_int().await.unwrap(), 205);
    assert_no_commerce_rows(1).await;
    let service = laravel::resolve::<WalletService>().await.unwrap();
    assert_eq!(
        service
            .wallet_for(&first)
            .await
            .unwrap()
            .balance_int()
            .await
            .unwrap(),
        0
    );
    assert_eq!(
        service
            .wallet_for(&second)
            .await
            .unwrap()
            .balance_int()
            .await
            .unwrap(),
        0
    );
}

#[laravel::test(app = crate::support::create_app)]
async fn explicit_receiving_wallet_preserves_original_product_tax_and_stock_policy(
    _app: laravel::Application,
) {
    let buyer = BuyerFactory::create().await.unwrap();
    let product = ItemTaxFactory::create("taxable product", 99, 1)
        .await
        .unwrap();
    let service = laravel::resolve::<WalletService>().await.unwrap();
    let receiving = service
        .create_wallet(
            &product,
            vec![("name".into(), AttributeValue::Text("Sales".into()))],
        )
        .await
        .unwrap();
    buyer.deposit(200).await.unwrap();
    let meta = serde_json::json!({"channel":"web"});
    let cart = laravel::resolve::<Cart<'static>>()
        .await
        .unwrap()
        .with_item(
            &product,
            1,
            Some(100.into()),
            Some(WalletTarget::Wallet(&receiving)),
        )
        .unwrap()
        .with_meta(meta.clone())
        .unwrap();
    let transfers = laravel::resolve::<PaymentService>()
        .await
        .unwrap()
        .pay_cart(&buyer, &cart, false)
        .await
        .unwrap();
    assert_eq!(transfers.len(), 1);
    let (uuid, transfer) = &transfers[0];
    assert_eq!(uuid, &transfer.uuid());
    assert_eq!(buyer.balance_int().await.unwrap(), 93);
    assert_eq!(receiving.balance_int().await.unwrap(), 100);
    assert_eq!(
        service
            .wallet_for(&product)
            .await
            .unwrap()
            .balance_int()
            .await
            .unwrap(),
        0
    );
    assert_paid(
        transfer,
        key(buyer.wallet().await.unwrap().key()),
        key(receiving.key()),
        "-107",
        "100",
    )
    .await;
    assert_eq!(
        transfer.deposit().await.unwrap().unwrap().meta(),
        Some(meta.clone())
    );
    assert_eq!(
        transfer.withdraw().await.unwrap().unwrap().meta(),
        Some(meta)
    );
    let tables = laravel::resolve::<WalletTables>().await.unwrap();
    assert_eq!(
        laravel::db::table(tables.physical(&tables.transfer))
            .filter(laravel::db::col("id").eq(key(transfer.key())))
            .filter(laravel::db::col("fee").eq("7"))
            .count()
            .await
            .unwrap(),
        1
    );
}
