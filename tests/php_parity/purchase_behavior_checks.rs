//! Real SQL ledger precedence, transfer fallback and count-aware legacy selection.
use crate::support::{
    buyers::{Buyer, BuyerFactory},
    items::ItemFactory,
};
use jwallet::{
    basket::{BasketDto, BasketKey, ItemDto},
    models::{Transfer, WalletTarget},
    purchase::{PurchaseQuery, PurchaseQueryHandler, PurchaseService},
    state::WalletKey,
    transfer::TransferStatus,
};
use std::sync::Arc;
fn key(key: Option<WalletKey>) -> i64 {
    match key.unwrap() {
        WalletKey::Integer(id) => id,
        _ => panic!("integer SQL key"),
    }
}
async fn transfer(
    from: &Buyer,
    to: &dyn jwallet::models::WalletOwner,
    status: TransferStatus,
) -> Arc<Transfer> {
    let result = laravel::resolve::<jwallet::wallet::WalletService>()
        .await
        .unwrap()
        .force_transfer(
            WalletTarget::Holder(from),
            WalletTarget::Holder(to),
            0,
            None,
        )
        .await
        .unwrap();
    laravel::db::table(jwallet::persistence::physical(&result.get_table()))
        .filter(laravel::db::col("id").eq(key(result.key())))
        .update(laravel::db::values! {status:status.name()})
        .await
        .unwrap();
    result.refresh().await.unwrap()
}
async fn ledger(transfer: &Transfer) {
    let table = laravel::resolve::<jwallet::models::Purchase>()
        .await
        .unwrap()
        .get_table();
    laravel::db::table(jwallet::persistence::physical(&table)).insert(laravel::db::values!{transfer_id:key(transfer.key()),from_id:key(transfer.from_key()),to_id:key(transfer.to_key()),status:transfer.status().name(),created_at:laravel::now().timestamp(),updated_at:laravel::now().timestamp()}).await.unwrap();
}
#[laravel::test(app=crate::support::create_app)]
async fn latest_eligible_ledger_rows_win_before_newer_transfer_fallback(
    _app: laravel::Application,
) {
    let buyer = BuyerFactory::create().await.unwrap();
    let product = ItemFactory::create("ledger", 1, 10).await.unwrap();
    let paid = transfer(&buyer, &product, TransferStatus::Paid).await;
    ledger(&paid).await;
    let gift = transfer(&buyer, &product, TransferStatus::Gift).await;
    ledger(&gift).await;
    let _newer = transfer(&buyer, &product, TransferStatus::Paid).await;
    let query = laravel::resolve::<PurchaseQueryHandler>().await.unwrap();
    assert_eq!(
        query
            .one(PurchaseQuery::create(&buyer, &product, false, None))
            .await
            .unwrap()
            .expect("paid ledger match")
            .key(),
        paid.key()
    );
    assert_eq!(
        query
            .one(PurchaseQuery::create(&buyer, &product, true, None))
            .await
            .unwrap()
            .expect("gift ledger match")
            .key(),
        gift.key()
    );
}
#[laravel::test(app=crate::support::create_app)]
async fn missing_ledger_falls_back_to_latest_eligible_transfer(_app: laravel::Application) {
    let buyer = BuyerFactory::create().await.unwrap();
    let product = ItemFactory::create("fallback", 1, 10).await.unwrap();
    let paid = transfer(&buyer, &product, TransferStatus::Paid).await;
    let gift = transfer(&buyer, &product, TransferStatus::Gift).await;
    let _refunded = transfer(&buyer, &product, TransferStatus::Refund).await;
    let query = laravel::resolve::<PurchaseQueryHandler>().await.unwrap();
    let result = query
        .apply(vec![
            (
                BasketKey::Text("strict".into()),
                PurchaseQuery::create(&buyer, &product, false, None),
            ),
            (
                BasketKey::Integer(8),
                PurchaseQuery::create(&buyer, &product, true, None),
            ),
        ])
        .await
        .unwrap();
    assert_eq!(result.len(), 2);
    assert_eq!(result[0].0, BasketKey::Text("strict".into()));
    assert_eq!(
        result[0].1.as_ref().expect("paid fallback").key(),
        paid.key()
    );
    assert_eq!(result[1].0, BasketKey::Integer(8));
    assert_eq!(
        result[1].1.as_ref().expect("gift fallback").key(),
        gift.key()
    );
}
#[laravel::test(app=crate::support::create_app)]
async fn receiving_override_uses_its_wallet_without_crossing_customer_scope(
    _app: laravel::Application,
) {
    let buyer = BuyerFactory::create().await.unwrap();
    let other = BuyerFactory::create().await.unwrap();
    let receiver = BuyerFactory::create().await.unwrap();
    let product = ItemFactory::create("receiving", 1, 10).await.unwrap();
    let paid = transfer(&buyer, &receiver, TransferStatus::Paid).await;
    ledger(&paid).await;
    let _foreign = transfer(&other, &receiver, TransferStatus::Paid).await;
    let query = laravel::resolve::<PurchaseQueryHandler>().await.unwrap();
    assert!(
        query
            .one(PurchaseQuery::create(&buyer, &product, false, None))
            .await
            .unwrap()
            .is_none()
    );
    assert_eq!(
        query
            .one(PurchaseQuery::create(
                &buyer,
                &product,
                false,
                Some(WalletTarget::Holder(&receiver))
            ))
            .await
            .unwrap()
            .expect("receiving match")
            .key(),
        paid.key()
    );
}
#[laravel::test(app=crate::support::create_app)]
async fn legacy_selection_consumes_each_latest_transfer_once_by_requested_count(
    _app: laravel::Application,
) {
    let buyer = BuyerFactory::create().await.unwrap();
    let receiver = BuyerFactory::create().await.unwrap();
    let product = ItemFactory::create("legacy", 1, 10).await.unwrap();
    let first = transfer(&buyer, &receiver, TransferStatus::Paid).await;
    let second = transfer(&buyer, &receiver, TransferStatus::Paid).await;
    let gift = transfer(&buyer, &receiver, TransferStatus::Gift).await;
    let basket = BasketDto::new(
        vec![
            (
                BasketKey::Integer(1),
                Arc::new(ItemDto::new(
                    &product,
                    1,
                    None,
                    Some(WalletTarget::Holder(&receiver)),
                )),
            ),
            (
                BasketKey::Integer(2),
                Arc::new(ItemDto::new(
                    &product,
                    2,
                    None,
                    Some(WalletTarget::Holder(&receiver)),
                )),
            ),
        ],
        serde_json::json!([]),
        None,
    );
    let service = laravel::resolve::<PurchaseService>().await.unwrap();
    let strict = service.already(&buyer, &basket, false).await.unwrap();
    assert_eq!(
        strict.iter().map(|v| v.key()).collect::<Vec<_>>(),
        vec![second.key(), first.key()]
    );
    let with_gifts = service.already(&buyer, &basket, true).await.unwrap();
    assert_eq!(
        with_gifts.iter().map(|v| v.key()).collect::<Vec<_>>(),
        vec![gift.key(), second.key(), first.key()]
    );
}

#[laravel::test(app = crate::support::create_app)]
async fn successful_payment_records_one_ledger_row_for_its_actual_transfer(
    _app: laravel::Application,
) {
    let buyer = BuyerFactory::create().await.unwrap();
    let product = ItemFactory::create("ledger-write", 1, 10).await.unwrap();
    buyer.deposit(10).await.unwrap();
    let transfer = laravel::resolve::<jwallet::payment::PaymentService>()
        .await
        .unwrap()
        .pay(&buyer, &product, false)
        .await
        .unwrap();
    assert_eq!(transfer.status(), TransferStatus::Paid);
    let table = laravel::resolve::<jwallet::models::Purchase>()
        .await
        .unwrap()
        .get_table();
    let rows = laravel::db::table(jwallet::persistence::physical(&table))
        .filter(laravel::db::col("transfer_id").eq(key(transfer.key())))
        .count()
        .await
        .unwrap();
    assert_eq!(rows, 1);
}

#[laravel::test(app=crate::support::create_app)]
async fn refunds_preload_selected_legs_and_withdrawal_wallet(_app: laravel::Application) {
    let buyer = BuyerFactory::create().await.unwrap();
    let product = ItemFactory::create("preload", 1, 10).await.unwrap();
    let _older = transfer(&buyer, &product, TransferStatus::Paid).await;
    let newest = transfer(&buyer, &product, TransferStatus::Paid).await;
    let _gift = transfer(&buyer, &product, TransferStatus::Gift).await;
    let basket = BasketDto::new(
        vec![(
            BasketKey::Integer(1),
            Arc::new(ItemDto::new(&product, 1, None, None)),
        )],
        serde_json::json!([]),
        None,
    );
    let selected = PurchaseService
        .already(&buyer, &basket, false)
        .await
        .unwrap();
    assert_eq!(selected.len(), 1);
    assert_eq!(selected[0].key(), newest.key());
    assert!(selected[0].relation_loaded("withdraw"));
    assert!(selected[0].relation_loaded("deposit"));
    let withdrawal = selected[0].withdraw().await.unwrap().unwrap();
    assert!(withdrawal.relation_loaded("wallet"));
    assert_eq!(
        withdrawal.wallet().await.unwrap().unwrap().key(),
        newest.from_key()
    );
    assert_eq!(
        selected[0].deposit().await.unwrap().unwrap().key(),
        newest.deposit().await.unwrap().unwrap().key()
    );
}

#[laravel::test(app=crate::support::create_app)]
async fn refunds_have_an_index_for_wallet_pair_and_latest_live_rows(_app: laravel::Application) {
    let tables = jwallet::persistence::tables();
    assert!(
        laravel::db::default_connection()
            .unwrap()
            .schema()
            .has_index(
                tables.physical(&tables.transfer),
                ["from_id", "to_id", "deleted_at", "id"]
            )
            .await
            .unwrap()
    );
}

#[laravel::test(app=crate::support::create_app)]
async fn refund_read_count_stays_constant_for_multiple_items(_app: laravel::Application) {
    use std::sync::atomic::{AtomicUsize, Ordering};
    let buyer = BuyerFactory::create().await.unwrap();
    let product = ItemFactory::create("bulk refund", 1, 10).await.unwrap();
    for _ in 0..10 {
        transfer(&buyer, &product, TransferStatus::Paid).await;
    }
    let tables = jwallet::persistence::tables();
    let ledger = tables.physical(&tables.transaction);
    let wallets = tables.physical(&tables.wallet);
    let transfers = tables.physical(&tables.transfer);
    let reads = Arc::new(AtomicUsize::new(0));
    let observed = reads.clone();
    laravel::db::listen(move |query| {
        if query.sql.to_ascii_lowercase().starts_with("select")
            && [&ledger, &wallets, &transfers]
                .iter()
                .any(|table| query.sql.contains(table.as_str()))
        {
            observed.fetch_add(1, Ordering::SeqCst);
        }
    });
    for quantity in [1, 10] {
        let basket = BasketDto::new(
            vec![(
                BasketKey::Integer(1),
                Arc::new(ItemDto::new(&product, quantity, None, None)),
            )],
            serde_json::json!([]),
            None,
        );
        let selected = PurchaseService
            .already(&buyer, &basket, false)
            .await
            .unwrap();
        assert_eq!(selected.len(), quantity as usize);
        for transfer in selected {
            assert!(
                transfer
                    .withdraw()
                    .await
                    .unwrap()
                    .unwrap()
                    .wallet()
                    .await
                    .unwrap()
                    .is_some()
            );
            assert!(transfer.deposit().await.unwrap().is_some());
        }
        // One candidate query, one combined leg query, one withdrawal-wallet query.
        assert_eq!(reads.swap(0, Ordering::SeqCst), 3);
    }
}
