//! Treat reserved-looking host metadata as ordinary JSON data.
#[test]
fn metadata_private_transport_key_is_data_instead_of_a_deserializer_command() {
    let actual = jwallet::json::decode_metadata(r#"{"$serde_json::private::RawValue":"not-json"}"#);
    assert!(
        actual.is_ok(),
        "valid metadata JSON was rejected: {actual:?}"
    );
    assert_eq!(
        actual.unwrap(),
        serde_json::json!({"$serde_json::private::RawValue":"not-json"})
    );
}
#[laravel::test(app=crate::support::create_app)]
async fn metadata_private_transport_key_survives_real_deposit_and_sql_hydration(
    _app: laravel::Application,
) {
    let user = crate::support::users::UserFactory::create().await.unwrap();
    let meta = serde_json::json!({"$serde_json::private::RawValue":"123"});
    let transaction = user
        .deposit_with_options(1, Some(meta.clone()), true)
        .await
        .unwrap();
    let loaded = jwallet::persistence::transaction_by_id(transaction.key().as_ref())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(loaded.meta(), Some(meta));
    assert_eq!(user.balance_int().await.unwrap(), 1);
}
