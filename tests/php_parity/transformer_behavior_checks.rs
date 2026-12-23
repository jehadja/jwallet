//! Configured extraction, raw scalar identity and actual SQL extra columns.
use crate::support::{buyers::BuyerFactory, models::TestTransaction};
use jwallet::{
    models::TransactionType,
    records::AttributeValue as A,
    state::WalletKey,
    transform::{DefaultTransactionDtoTransformer, TransactionDto, TransactionDtoTransformer},
};
fn key(value: Option<WalletKey>) -> i64 {
    match value.unwrap() {
        WalletKey::Integer(id) => id,
        _ => panic!("integer SQL key"),
    }
}
#[test]
fn default_transformer_retains_all_actual_dto_fields_and_amount_tag() {
    let date: laravel::time::ZonedDateTime = "2024-01-02T03:04:05+00:00[UTC]".parse().unwrap();
    let dto = TransactionDto {
        uuid: "uuid".into(),
        payable_type: "holder".into(),
        payable_id: WalletKey::Text("007".into()),
        wallet_id: 12,
        transaction_type: TransactionType::Withdraw,
        amount: "-123456789012345678901234567890.01".into(),
        confirmed: false,
        meta: Some(serde_json::json!({"tag":0})),
        created_at: date.clone(),
        updated_at: date.clone(),
    };
    let attributes = DefaultTransactionDtoTransformer.extract(&dto).unwrap();
    assert_eq!(attributes.len(), 10);
    let value = |key: &str| &attributes.iter().find(|(name, _)| name == key).unwrap().1;
    assert!(matches!(value("payable_id"),A::Text(value) if value=="007"));
    assert!(
        matches!(value("amount"),A::Text(value) if value=="-123456789012345678901234567890.01")
    );
    assert!(matches!(value("confirmed"), A::Bool(false)));
    assert!(matches!(value("created_at"),A::DateTime(value) if value==date));
    assert!(matches!(value("updated_at"),A::DateTime(value) if value==date));
}
#[laravel::test(app=crate::support::extensions::create_extension_app)]
async fn configured_scalar_extension_keeps_its_type_on_the_created_record(
    _app: laravel::Application,
) {
    let buyer = BuyerFactory::create().await.unwrap();
    let transaction = buyer
        .deposit_with_options(1, Some(serde_json::json!({"bank_method":0})), true)
        .await
        .unwrap();
    assert!(matches!(
        transaction
            .record::<TestTransaction>()
            .unwrap()
            .raw_bank_method(),
        Some(A::Integer(0))
    ));
}
#[laravel::test(app=crate::support::extensions::create_extension_app)]
async fn saving_custom_transaction_attributes_updates_the_real_extra_column(
    _app: laravel::Application,
) {
    let buyer = BuyerFactory::create().await.unwrap();
    let transaction = buyer.deposit(1).await.unwrap();
    transaction
        .record_state()
        .unwrap()
        .set_attribute("bank_method", A::Text("cash's".into()));
    transaction.save().await.unwrap();
    let actual = laravel::db::table(jwallet::persistence::physical(&transaction.get_table()))
        .filter(laravel::db::col("id").eq(key(transaction.key())))
        .select(["bank_method"])
        .first::<Option<String>>()
        .await
        .unwrap()
        .unwrap();
    assert_eq!(actual.as_deref(), Some("cash's"));
}
#[laravel::test(app=crate::support::extensions::create_extension_app)]
async fn query_hydration_retains_columns_added_by_the_configured_extension(
    _app: laravel::Application,
) {
    let buyer = BuyerFactory::create().await.unwrap();
    let transaction = buyer.deposit(1).await.unwrap();
    laravel::db::table(jwallet::persistence::physical(&transaction.get_table()))
        .filter(laravel::db::col("id").eq(key(transaction.key())))
        .update(laravel::db::values! {bank_method:"loaded"})
        .await
        .unwrap();
    let loaded = jwallet::persistence::transaction_by_id(transaction.key().as_ref())
        .await
        .unwrap()
        .unwrap();
    assert!(
        matches!(loaded.record::<TestTransaction>().unwrap().raw_bank_method(),Some(A::Text(value)) if value=="loaded")
    );
}
