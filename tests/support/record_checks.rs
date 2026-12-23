//! Infrastructure proofs use supplied raw fields, not expected wallet balances.
use super::models::*;
use jwallet::records::*;
use jwallet::state::WalletKey;
use std::sync::Arc;

#[test]
fn raw_seed_observation_retains_missing_null_type_scale_and_originals() {
    let state = TransactionRecordState::from_seed(RecordSeed {
        table: Some("custom_transactions".into()),
        connection: Some("qa-configured-connection".into()),
        key: Some(WalletKey::Text("uuid-key".into())),
        exists: true,
        attributes: vec![
            ("amount".into(), AttributeValue::Text("0001.00".into())),
            ("bank_method".into(), AttributeValue::Text("wire".into())),
            ("nullable".into(), AttributeValue::Null),
            ("float".into(), AttributeValue::LegacyFloat(-0.0)),
            (
                "metadata".into(),
                AttributeValue::Json(serde_json::json!({"second":2,"first":1})),
            ),
        ],
        original: vec![("amount".into(), AttributeValue::Integer(1))],
    });
    assert!(state.exists());
    assert_eq!(
        state.configured_connection().as_deref(),
        Some("qa-configured-connection")
    );
    assert_eq!(state.stored_table().as_deref(), Some("custom_transactions"));
    assert_eq!(state.key(), Some(WalletKey::Text("uuid-key".into())));
    assert!(state.attribute("missing").is_none());
    assert!(matches!(
        state.attribute("nullable"),
        Some(AttributeValue::Null)
    ));
    assert!(
        matches!(state.attribute("amount"),Some(AttributeValue::Text(value)) if value=="0001.00")
    );
    assert!(matches!(
        state.original_attribute("amount"),
        Some(AttributeValue::Integer(1))
    ));
    assert!(
        matches!(state.attribute("float"),Some(AttributeValue::LegacyFloat(value)) if value.to_bits()==(-0.0f64).to_bits())
    );
    let Some(AttributeValue::Json(metadata)) = state.attribute("metadata") else {
        panic!("actual metadata");
    };
    assert_eq!(
        metadata
            .as_object()
            .unwrap()
            .keys()
            .map(String::as_str)
            .collect::<Vec<_>>(),
        vec!["second", "first"]
    );
}

#[test]
fn typed_record_projection_shares_actual_input_state_without_a_second_facade() {
    let state = Arc::new(TransactionRecordState::from_seed(RecordSeed {
        attributes: vec![("bank_method".into(), AttributeValue::Text("wire".into()))],
        ..RecordSeed::empty()
    }));
    let record = TestTransactionFactory.make(Arc::clone(&state)).unwrap();
    let transaction = jwallet::models::Transaction::from_record(record);
    let actual = transaction
        .record::<TestTransaction>()
        .expect("actual selected concrete transaction");
    assert!(matches!(actual.raw_bank_method(),Some(AttributeValue::Text(value)) if value=="wire"));
    assert_eq!(actual.bank_method().as_deref(), Some("wire"));
    assert!(Arc::ptr_eq(actual.state(), &state));
    assert!(Arc::ptr_eq(transaction.record_state().unwrap(), &state));
    assert!(transaction.record::<TestWallet>().is_none());
    let wallet_state = Arc::new(WalletRecordState::from_seed(RecordSeed::empty()));
    let wallet = jwallet::models::Wallet::from_record(
        TestWalletFactory.make(Arc::clone(&wallet_state)).unwrap(),
    );
    assert!(Arc::ptr_eq(
        wallet.record::<TestWallet>().unwrap().state(),
        &wallet_state
    ));
    assert!(Arc::ptr_eq(wallet.record_state().unwrap(), &wallet_state));
    let transfer_state = Arc::new(TransferRecordState::from_seed(RecordSeed::empty()));
    let transfer = jwallet::models::Transfer::from_record(
        TestTransferFactory
            .make(Arc::clone(&transfer_state))
            .unwrap(),
    );
    assert!(Arc::ptr_eq(
        transfer.record::<TestTransfer>().unwrap().state(),
        &transfer_state
    ));
    assert!(Arc::ptr_eq(
        transfer.record_state().unwrap(),
        &transfer_state
    ));
}

#[laravel::test(app=crate::support::create_app)]
async fn actual_container_factories_and_relation_selector_are_independent(
    _app: laravel::Application,
) {
    let base = laravel::resolve::<dyn WalletRecordFactory>().await.unwrap();
    let configured = laravel::resolve::<ConfiguredRecordFactories>()
        .await
        .unwrap();
    let selected = configured.wallet_factory();
    let replacement: Arc<dyn WalletRecordFactory> = Arc::new(TestWalletFactory);
    configured.set_wallet_factory(Arc::clone(&replacement));
    assert!(Arc::ptr_eq(&configured.wallet_factory(), &replacement));
    assert!(!Arc::ptr_eq(&selected, &replacement));
    assert!(std::ptr::eq(
        &*base,
        &*laravel::resolve::<dyn WalletRecordFactory>().await.unwrap()
    ));
    let transaction: Arc<dyn TransactionRecordFactory> = Arc::new(TestTransactionFactory);
    configured.set_transaction_factory(Arc::clone(&transaction));
    assert!(Arc::ptr_eq(&configured.transaction_factory(), &transaction));
    let transfer: Arc<dyn TransferRecordFactory> = Arc::new(TestTransferFactory);
    configured.set_transfer_factory(Arc::clone(&transfer));
    assert!(Arc::ptr_eq(&configured.transfer_factory(), &transfer));
}

#[derive(laravel::db::FromRow)]
struct HydratedCustomRow {
    id: i64,
    amount: String,
    bank_method: Option<String>,
}

#[laravel::test(app=crate::support::create_app)]
async fn actual_selected_sql_table_round_trip_reaches_same_typed_record_factory(
    _app: laravel::Application,
) {
    use laravel::db::{self, values};
    db::query!("CREATE TABLE teststransaction_custom (id INTEGER PRIMARY KEY, amount TEXT NOT NULL, bank_method TEXT NULL)").statement().await.unwrap();
    db::query!("CREATE TABLE qa_unused_transactions (id INTEGER PRIMARY KEY, amount TEXT NOT NULL, bank_method TEXT NULL)").statement().await.unwrap();
    // Logical model name and physical SQL name are separate in the PHP test host.
    // Native Laravel Rust has no implicit connection prefix; this fixture spells it out.
    let actual_logical_table = String::from("transaction_custom");
    let actual_selected_table = format!("tests{actual_logical_table}");
    let raw_amount = "100000000000000000000001";
    db::table(actual_selected_table.as_str())
        .insert(values! {id:7,amount:raw_amount,bank_method:"wire"})
        .await
        .unwrap();
    assert_eq!(
        db::table("qa_unused_transactions").count().await.unwrap(),
        0
    );
    let stored = db::table(actual_selected_table.as_str())
        .filter(db::col("id").eq(7))
        .first::<HydratedCustomRow>()
        .await
        .unwrap()
        .unwrap();
    let state = Arc::new(TransactionRecordState::from_seed(RecordSeed {
        table: Some(actual_logical_table.clone()),
        connection: None,
        key: Some(WalletKey::Integer(stored.id)),
        exists: true,
        attributes: vec![
            ("amount".into(), AttributeValue::Text(stored.amount.clone())),
            (
                "bank_method".into(),
                stored
                    .bank_method
                    .clone()
                    .map(AttributeValue::Text)
                    .unwrap_or(AttributeValue::Null),
            ),
        ],
        original: vec![("amount".into(), AttributeValue::Text(stored.amount))],
    }));
    assert_eq!(
        state.stored_table().as_deref(),
        Some(actual_logical_table.as_str())
    );
    let actual_factory = laravel::resolve::<dyn TransactionRecordFactory>()
        .await
        .unwrap();
    let transaction =
        jwallet::models::Transaction::from_record(actual_factory.make(Arc::clone(&state)).unwrap());
    let actual = transaction
        .record::<TestTransaction>()
        .expect("actual database-hydrated configured record");
    assert_eq!(actual.bank_method().as_deref(), Some("wire"));
    assert!(Arc::ptr_eq(actual.state(), &state));
    assert!(
        matches!(transaction.record_state().unwrap().original_attribute("amount"),Some(AttributeValue::Text(value)) if value==raw_amount)
    );
}

#[laravel::test(app=crate::support::create_app)]
async fn assignment_policy_stores_only_explicit_host_input_and_reuses_actual_binding(
    _app: laravel::Application,
) {
    let first = laravel::resolve::<jwallet::records::AttributeAssignmentPolicy>()
        .await
        .unwrap();
    let second = laravel::resolve::<jwallet::records::AttributeAssignmentPolicy>()
        .await
        .unwrap();
    assert!(std::ptr::eq(&*first, &*second));
    assert!(!first.prevent_silent_discard());
    first.set_prevent_silent_discard(true);
    assert!(second.prevent_silent_discard());
    first.set_prevent_silent_discard(false);
    assert!(!second.prevent_silent_discard());
    assert!(!jwallet::records::AttributeAssignmentPolicy::default().prevent_silent_discard());
}
