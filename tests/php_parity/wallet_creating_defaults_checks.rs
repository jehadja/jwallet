//! Typed wallet creation defaults follow the source merge precedence.
use crate::support::users::UserFactory;
use jwallet::{config::WalletCreatingConfig, records::AttributeValue as A, wallet::WalletService};
fn defaults() -> Vec<(String, A)> {
    vec![
        ("name".into(), A::Text("configured name".into())),
        ("slug".into(), A::Text("configured-slug".into())),
        (
            "description".into(),
            A::Text("configured description".into()),
        ),
        (
            "meta".into(),
            A::Json(serde_json::json!({"configured":true})),
        ),
        (
            "balance".into(),
            A::Text("123456789012345678901234567890".into()),
        ),
        ("decimal_places".into(), A::Integer(3)),
    ]
}
#[laravel::test(app=crate::support::create_app)]
async fn named_wallet_inherits_all_typed_creating_defaults(_app: laravel::Application) {
    let user = UserFactory::create().await.unwrap();
    laravel::resolve::<WalletCreatingConfig>()
        .await
        .unwrap()
        .set_attributes(defaults());
    let w = laravel::resolve::<WalletService>()
        .await
        .unwrap()
        .create_wallet(&user, vec![])
        .await
        .unwrap();
    assert_eq!(w.name(), "configured name");
    assert_eq!(w.slug(), "configured-slug");
    assert_eq!(
        w.record_state().unwrap().attribute("description"),
        Some(A::Text("configured description".into()))
    );
    assert_eq!(
        w.record_state().unwrap().attribute("meta"),
        Some(A::Json(serde_json::json!({"configured":true})))
    );
    assert_eq!(w.balance().await.unwrap(), "123456789012345678901234567890");
    assert_eq!(w.decimal_places(), 3);
}
#[laravel::test(app=crate::support::create_app)]
async fn caller_attributes_override_defaults_and_holder_identity_stays_forced(
    _app: laravel::Application,
) {
    let user = UserFactory::create().await.unwrap();
    laravel::resolve::<WalletCreatingConfig>()
        .await
        .unwrap()
        .set_attributes(defaults());
    let w = laravel::resolve::<WalletService>()
        .await
        .unwrap()
        .create_wallet(
            &user,
            vec![
                ("name".into(), A::Text("caller".into())),
                ("slug".into(), A::Text("caller-slug".into())),
                ("balance".into(), A::Integer(7)),
                ("holder_id".into(), A::Integer(999)),
                ("holder_type".into(), A::Text("wrong".into())),
            ],
        )
        .await
        .unwrap();
    assert_eq!(w.name(), "caller");
    assert_eq!(w.slug(), "caller-slug");
    assert_eq!(w.balance().await.unwrap(), "7");
    assert_eq!(
        w.holder_key(),
        Some(jwallet::state::WalletKey::Integer(user.key()))
    );
    assert_ne!(w.holder_type(), "wrong");
    assert_eq!(
        w.record_state().unwrap().attribute("description"),
        Some(A::Text("configured description".into()))
    );
}
#[laravel::test(app=crate::support::create_app)]
async fn default_property_overrides_creating_name_slug_meta_balance_but_inherits_description(
    _app: laravel::Application,
) {
    let user = UserFactory::create().await.unwrap();
    laravel::resolve::<WalletCreatingConfig>()
        .await
        .unwrap()
        .set_attributes(defaults());
    let w = user.wallet().await.unwrap();
    assert_eq!(w.name(), "Default Wallet");
    assert_eq!(w.slug(), "default");
    assert_eq!(w.balance().await.unwrap(), "0");
    assert!(!w.exists());
    assert_eq!(w.decimal_places(), 3);
    assert_eq!(
        w.record_state().unwrap().attribute("description"),
        Some(A::Text("configured description".into()))
    );
    assert_eq!(
        w.record_state().unwrap().attribute("meta"),
        Some(A::Json(serde_json::json!([])))
    );
}
