//! A dynamic slug changes missing default attributes, not the configured relation predicate.
use crate::support::user_dynamic::UserDynamicFactory;
use jwallet::{records::AttributeValue as A, wallet::WalletService};
#[laravel::test(app=crate::support::create_app)]
async fn existing_configured_default_is_selected_before_dynamic_missing_attributes(
    _app: laravel::Application,
) {
    let user = UserDynamicFactory::create().await.unwrap();
    let service = laravel::resolve::<WalletService>().await.unwrap();
    let stored = service
        .create_wallet(
            &user,
            vec![
                ("name".into(), A::Text("configured-default".into())),
                ("slug".into(), A::Text("default".into())),
            ],
        )
        .await
        .unwrap();
    let relation = user.wallet().await.unwrap();
    assert!(relation.exists());
    assert_eq!(relation.key(), stored.key());
    assert_eq!(relation.slug(), "default");
}
#[laravel::test(app=crate::support::create_app)]
async fn named_dynamic_slug_does_not_replace_the_configured_default_relation_filter(
    _app: laravel::Application,
) {
    let user = UserDynamicFactory::create().await.unwrap();
    let dynamic = format!("default-{}", user.email());
    let service = laravel::resolve::<WalletService>().await.unwrap();
    let named = service
        .create_wallet(
            &user,
            vec![
                ("name".into(), A::Text("named-dynamic".into())),
                ("slug".into(), A::Text(dynamic.clone())),
            ],
        )
        .await
        .unwrap();
    let relation = user.wallet().await.unwrap();
    assert!(!relation.exists());
    assert_eq!(relation.key(), None);
    assert_eq!(relation.slug(), dynamic);
    assert_ne!(relation.uuid(), named.uuid());
    assert_eq!(
        service.get_by_slug(&user, &dynamic).await.unwrap().key(),
        named.key()
    );
}
