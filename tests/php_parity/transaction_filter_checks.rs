//! Real SQL filtering, grouped query callbacks and native pagination.
use crate::support::users::UserFactory;
use jwallet::{
    models::{ModelOwner, Transaction},
    records::{
        ConfiguredRecordFactories, TransactionRecord, TransactionRecordFactory,
        TransactionRecordState,
    },
    state::WalletKey,
};
use laravel::time::{Dates, ToSpan};
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};

#[laravel::test(app = crate::support::create_app)]
async fn metadata_and_date_filters_apply_to_real_scoped_rows(_app: laravel::Application) {
    let user = UserFactory::create().await.unwrap();
    let other = UserFactory::create().await.unwrap();
    let first = user.deposit(1).await.unwrap();
    let second = user
        .deposit_with_options(2, Some(serde_json::json!({"account":"blue's"})), true)
        .await
        .unwrap();
    let third = user
        .deposit_with_options(3, Some(serde_json::json!({"account":"red"})), true)
        .await
        .unwrap();
    other
        .deposit_with_options(4, Some(serde_json::json!({"account":"red"})), true)
        .await
        .unwrap();
    let base = laravel::now().minus(1.days());
    for (index, transaction) in [&first, &second, &third].into_iter().enumerate() {
        let timestamp = base
            .plus(i64::try_from(index).unwrap().seconds())
            .timestamp();
        laravel::db::table(jwallet::persistence::physical(&transaction.get_table()))
            .filter(laravel::db::col("uuid").eq(transaction.uuid()))
            .update(laravel::db::values! {created_at: timestamp})
            .await
            .unwrap();
    }
    assert_eq!(
        user.transactions()
            .await
            .unwrap()
            .where_meta_null()
            .count()
            .await
            .unwrap(),
        1
    );
    assert_eq!(
        user.transactions()
            .await
            .unwrap()
            .where_meta_text_in("account", &["blue's", "red"])
            .where_created_between(base.plus(1.seconds()), base.plus(2.seconds()))
            .count()
            .await
            .unwrap(),
        2
    );
    assert_eq!(
        user.transactions()
            .await
            .unwrap()
            .where_meta_text_in("account", &[])
            .count()
            .await
            .unwrap(),
        0
    );
    assert_eq!(
        user.transactions()
            .await
            .unwrap()
            .where_created_between(base.plus(2.seconds()), base.plus(1.seconds()))
            .count()
            .await
            .unwrap(),
        0
    );
}

#[laravel::test(app = crate::support::create_app)]
async fn nested_callback_executes_once_and_merges_only_grouped_predicates(
    _app: laravel::Application,
) {
    let user = UserFactory::create().await.unwrap();
    let other = UserFactory::create().await.unwrap();
    user.deposit(10).await.unwrap();
    user.deposit(20).await.unwrap();
    other.deposit(30).await.unwrap();
    let wallet_table = jwallet::persistence::physical(&jwallet::persistence::wallet_table());
    let transaction_table =
        jwallet::persistence::physical(&jwallet::persistence::transaction_table());
    let calls = AtomicUsize::new(0);
    let seen = AtomicUsize::new(0);
    let query = Transaction::query()
        .where_confirmed(true)
        .where_nested(async |query| {
            calls.fetch_add(1, Ordering::SeqCst);
            let query = query
                .where_payable_type(&ModelOwner::holder_ref(&user).kind)
                .where_payable_id(WalletKey::Integer(user.key()))
                .join(
                    &wallet_table,
                    &format!("{transaction_table}.wallet_id"),
                    &format!("{wallet_table}.id"),
                )
                .select(&[
                    format!("{transaction_table}.*"),
                    format!("{wallet_table}.name"),
                ]);
            seen.store(query.get().await?.len(), Ordering::SeqCst);
            Ok(query)
        })
        .await
        .unwrap();
    assert_eq!(calls.load(Ordering::SeqCst), 1);
    assert_eq!(seen.load(Ordering::SeqCst), 2);
    let transactions = query.get().await.unwrap();
    assert_eq!(transactions.len(), 2);
    assert!(
        transactions
            .iter()
            .all(|transaction| transaction.payable_key() == Some(WalletKey::Integer(user.key())))
    );
    let contradictory = user
        .transactions()
        .await
        .unwrap()
        .where_confirmed(true)
        .where_nested(async |query| Ok(query.where_confirmed(false)))
        .await
        .unwrap();
    assert_eq!(contradictory.count().await.unwrap(), 0);
}

#[laravel::test(app = crate::support::create_app)]
async fn pagination_uses_ordered_rows_and_reports_the_actual_next_page(_app: laravel::Application) {
    let user = UserFactory::create().await.unwrap();
    let mut ids = Vec::new();
    for amount in 1..=5 {
        ids.push(user.deposit(amount).await.unwrap().key());
    }
    let query = user.transactions().await.unwrap().order_created_at_desc();
    let first = query.paginate(2, 1).await.unwrap();
    let second = query.paginate(2, 2).await.unwrap();
    let third = query.paginate(2, 3).await.unwrap();
    assert_eq!(first.items().len(), 2);
    assert_eq!(second.items().len(), 2);
    assert_eq!(third.items().len(), 1);
    assert!(first.has_more_pages());
    assert!(second.has_more_pages());
    assert!(!third.has_more_pages());
    let actual: Vec<_> = first
        .items()
        .iter()
        .chain(second.items())
        .chain(third.items())
        .map(|transaction| transaction.key())
        .collect();
    ids.reverse();
    assert_eq!(actual, ids);
}

#[laravel::test(app = crate::support::create_app)]
async fn transaction_point_lookup_hydrates_only_the_requested_configured_record(
    _app: laravel::Application,
) {
    struct CountingFactory {
        inner: Arc<dyn TransactionRecordFactory>,
        calls: Arc<AtomicUsize>,
    }
    impl TransactionRecordFactory for CountingFactory {
        fn make(
            &self,
            state: Arc<TransactionRecordState>,
        ) -> Result<Arc<dyn TransactionRecord>, jwallet::Error> {
            self.calls.fetch_add(1, Ordering::SeqCst);
            self.inner.make(state)
        }
    }
    let user = UserFactory::create().await.unwrap();
    user.deposit(1).await.unwrap();
    let wanted = user.deposit(2).await.unwrap();
    user.deposit(3).await.unwrap();
    let factories = laravel::resolve::<ConfiguredRecordFactories>()
        .await
        .unwrap();
    let calls = Arc::new(AtomicUsize::new(0));
    factories.set_transaction_factory(Arc::new(CountingFactory {
        inner: factories.transaction_factory(),
        calls: calls.clone(),
    }));
    let found = jwallet::persistence::transaction_by_id(wanted.key().as_ref())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(found.key(), wanted.key());
    assert_eq!(found.amount(), "2");
    assert!(
        found
            .record::<crate::support::models::TestTransaction>()
            .is_some()
    );
    assert_eq!(calls.load(Ordering::SeqCst), 1);
}
