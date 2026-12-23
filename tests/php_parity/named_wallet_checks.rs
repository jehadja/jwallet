//! Named wallet operations on actual SQL holders, configured records and per-instance caches.
use crate::support::user_multi::{UserMulti, UserMultiFactory};
use jwallet::{
    ErrorKind, ErrorOrigin,
    models::{TransactionType, Wallet},
    records::AttributeValue as A,
    wallet::WalletService,
};
use std::sync::Arc;

fn named(value: &str) -> jwallet::records::Attributes {
    vec![("name".into(), A::Text(value.into()))]
}
fn integer_key(wallet: &Wallet) -> i64 {
    match wallet.key() {
        Some(jwallet::state::WalletKey::Integer(value)) => value,
        value => panic!("expected actual SQL key, got {value:?}"),
    }
}

#[laravel::test(app = crate::support::create_app)]
async fn creation_retains_attributes_and_uses_the_actual_holder_key(_app: laravel::Application) {
    let user = UserMultiFactory::create().await.unwrap();
    let service = laravel::resolve::<WalletService>().await.unwrap();
    let wallet = service
        .create_wallet(
            &user,
            vec![
                ("name".into(), A::Text("My Savings".into())),
                ("description".into(), A::Text("retained description".into())),
                ("decimal_places".into(), A::Integer(4)),
                (
                    "meta".into(),
                    A::Json(serde_json::json!({"currency":"EUR"})),
                ),
            ],
        )
        .await
        .unwrap();
    assert_eq!(wallet.slug(), "my-savings");
    assert_eq!(wallet.name(), "My Savings");
    assert_eq!(wallet.decimal_places(), 4);
    assert_eq!(wallet.currency(), "EUR");
    assert_eq!(
        wallet.holder_key(),
        Some(jwallet::state::WalletKey::Integer(user.key()))
    );
    assert!(wallet.exists());
    assert!(
        wallet
            .record::<crate::support::models::TestWallet>()
            .is_some()
    );
    assert!(!wallet.uuid().is_empty());
    let tables = laravel::resolve::<jwallet::config::WalletTables>()
        .await
        .unwrap();
    assert_eq!(
        laravel::db::table(tables.physical(&tables.wallet))
            .filter(laravel::db::col("id").eq(integer_key(&wallet)))
            .filter(laravel::db::col("description").eq("retained description"))
            .count()
            .await
            .unwrap(),
        1
    );
    wallet.deposit(25, None, true).await.unwrap();
    assert_eq!(wallet.balance_int().await.unwrap(), 25);
    assert_eq!(user.balance_int().await.unwrap(), 0);
    assert_eq!(
        wallet
            .transactions()
            .await
            .unwrap()
            .where_type(TransactionType::Deposit)
            .count()
            .await
            .unwrap(),
        1
    );
}

#[laravel::test(app = crate::support::create_app)]
async fn slug_cache_belongs_to_the_model_instance_and_missing_results_are_not_cached(
    _app: laravel::Application,
) {
    let user = UserMultiFactory::create().await.unwrap();
    let service = laravel::resolve::<WalletService>().await.unwrap();
    assert!(service.get_wallet(&user, "euro").await.unwrap().is_none());
    let wallet = service.create_wallet(&user, named("Euro")).await.unwrap();
    let cached = service.get_wallet_or_fail(&user, "euro").await.unwrap();
    assert!(Arc::ptr_eq(&wallet, &cached));
    let tables = laravel::resolve::<jwallet::config::WalletTables>()
        .await
        .unwrap();
    laravel::db::table(tables.physical(&tables.wallet))
        .filter(laravel::db::col("id").eq(integer_key(&wallet)))
        .update(laravel::db::values! {name: "changed in database"})
        .await
        .unwrap();
    assert_eq!(
        service
            .get_wallet_or_fail(&user, "euro")
            .await
            .unwrap()
            .name(),
        "Euro"
    );
    let fresh = UserMulti::find(user.key()).await.unwrap().unwrap();
    assert_eq!(
        service
            .get_wallet_or_fail(&fresh, "euro")
            .await
            .unwrap()
            .name(),
        "changed in database"
    );
    assert!(service.get_wallet(&user, "later").await.unwrap().is_none());
    service.create_wallet(&fresh, named("Later")).await.unwrap();
    assert!(service.get_wallet(&user, "later").await.unwrap().is_some());
    assert!(
        service
            .find_by_uuid(&wallet.uuid())
            .await
            .unwrap()
            .is_some()
    );
    assert_eq!(
        service.get_by_id(integer_key(&wallet)).await.unwrap().key(),
        wallet.key()
    );
}

#[laravel::test(app = crate::support::create_app)]
async fn relation_queries_scope_filters_and_loaded_state_to_the_holder(_app: laravel::Application) {
    let user = UserMultiFactory::create().await.unwrap();
    let other = UserMultiFactory::create().await.unwrap();
    let service = laravel::resolve::<WalletService>().await.unwrap();
    let euro = service.create_wallet(&user, named("Euro")).await.unwrap();
    let dollar = service
        .wallets(&user)
        .create(named("Dollar"))
        .await
        .unwrap();
    service.create_wallet(&other, named("Euro")).await.unwrap();
    assert_eq!(service.wallets(&user).count().await.unwrap(), 2);
    assert_eq!(
        service
            .wallets(&user)
            .where_uuid(&euro.uuid())
            .first()
            .await
            .unwrap()
            .unwrap()
            .key(),
        euro.key()
    );
    assert_eq!(
        service
            .wallets(&user)
            .where_in_uuids(&[dollar.uuid()])
            .count()
            .await
            .unwrap(),
        1
    );
    assert!(!service.relation_loaded(&user, "wallets").unwrap());
    service.load_wallets(&user).await.unwrap();
    assert!(service.relation_loaded(&user, "wallets").unwrap());
    assert_eq!(service.loaded_wallets(&user).await.unwrap().len(), 2);
    assert_eq!(service.wallets(&other).count().await.unwrap(), 1);
}

#[laravel::test(app = crate::support::create_app)]
async fn missing_getters_and_duplicate_slugs_return_their_typed_errors(_app: laravel::Application) {
    let user = UserMultiFactory::create().await.unwrap();
    let service = laravel::resolve::<WalletService>().await.unwrap();
    let missing = service
        .get_wallet_or_fail(&user, "absent")
        .await
        .err()
        .expect("missing named wallet must fail");
    assert_eq!(missing.kind(), ErrorKind::ModelNotFound);
    assert_eq!(missing.origin(), ErrorOrigin::Package);
    assert_eq!(missing.code(), "2048");
    let previous = missing.previous().expect("actual query failure");
    assert_eq!(previous.kind(), ErrorKind::RecordsNotFound);
    assert_eq!(previous.origin(), ErrorOrigin::External);
    assert_eq!(missing.message(), previous.message());
    let cause = previous
        .native_error::<laravel::model::ModelNotFound>()
        .expect("required slug lookup retains the framework cause");
    assert_eq!(
        cause.model,
        std::any::type_name::<crate::support::models::TestWallet>()
    );
    assert_eq!(cause.key, None);
    assert!(service.get_wallet(&user, "absent").await.unwrap().is_none());
    service.create_wallet(&user, named("Unique")).await.unwrap();
    let duplicate = service
        .create_wallet(&user, named("Unique"))
        .await
        .err()
        .expect("duplicate holder/slug must fail");
    assert_eq!(duplicate.kind(), ErrorKind::Query);
    assert!(
        service
            .find_by_slug(&user, "absent")
            .await
            .unwrap()
            .is_none()
    );
}
