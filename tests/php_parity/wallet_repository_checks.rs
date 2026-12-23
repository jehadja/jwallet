//! Real SQL repository projections and the default wallet query boundary.
use crate::support::users::UserFactory;
use jwallet::{
    models::{Wallet, WalletQueryProvider},
    records::AttributeValue as A,
    repository::WalletRepository,
    state::WalletKey,
};

fn balance(wallet: &Wallet) -> String {
    match wallet.raw_original_balance() {
        jwallet::NumberInput::Text(value) => value,
        jwallet::NumberInput::Integer(value) => value.to_string(),
        _ => panic!("exact balance"),
    }
}

fn key(wallet: &Wallet) -> i64 {
    match wallet.key().unwrap() {
        WalletKey::Integer(id) => id,
        _ => panic!("integer SQL key"),
    }
}

#[laravel::test(app = crate::support::create_app)]
async fn single_projection_overrides_balance_and_binds_literal_values(_app: laravel::Application) {
    let user = UserFactory::create().await.unwrap();
    let wallet = user.wallet().await.unwrap();
    wallet.save_quietly().await.unwrap();
    let repo = laravel::resolve::<WalletRepository>().await.unwrap();
    assert_eq!(
        repo.update_balances(
            vec![(key(&wallet), "999999999999999999999999999999".into())],
            vec![
                (
                    key(&wallet),
                    vec![
                        (
                            "balance".into(),
                            A::Text("123456789012345678901234567890".into())
                        ),
                        ("name".into(), A::Text("Owner's account".into())),
                        ("meta".into(), A::Text("{\"note\":\"a'b\"}".into()))
                    ]
                ),
                (999999, vec![("slug".into(), A::Null)]),
            ]
        )
        .await
        .unwrap(),
        1
    );
    wallet.refresh().await.unwrap();
    assert_eq!(balance(&wallet), "123456789012345678901234567890");
    assert_eq!(wallet.name(), "Owner's account");
    assert_eq!(wallet.meta(), Some(serde_json::json!({"note":"a'b"})));
    assert!(matches!(wallet.raw_original("meta"), Some(A::Text(_))));
}

#[laravel::test(app = crate::support::create_app)]
async fn batch_projection_nulls_missing_columns_and_ignores_unselected_rows(
    _app: laravel::Application,
) {
    let first = UserFactory::create().await.unwrap().wallet().await.unwrap();
    let second = UserFactory::create().await.unwrap().wallet().await.unwrap();
    let other = UserFactory::create().await.unwrap().wallet().await.unwrap();
    for wallet in [&first, &second, &other] {
        wallet
            .set_meta(Some(serde_json::json!({"old":true})))
            .unwrap();
        wallet.save_quietly().await.unwrap();
    }
    let original_name = second.name();
    let repo = laravel::resolve::<WalletRepository>().await.unwrap();
    assert_eq!(
        repo.update_balances(
            vec![(key(&first), 11.into()), (key(&second), 22.into())],
            vec![
                (
                    key(&first),
                    vec![("meta".into(), A::Text("{\"new\":true}".into()))]
                ),
                (
                    key(&other),
                    vec![("name".into(), A::Text("ignored".into()))]
                ),
            ]
        )
        .await
        .unwrap(),
        2
    );
    for wallet in [&first, &second, &other] {
        wallet.refresh().await.unwrap();
    }
    assert_eq!(balance(&first), "11");
    assert_eq!(balance(&second), "22");
    assert_eq!(first.meta(), Some(serde_json::json!({"new":true})));
    assert!(second.meta().is_none());
    assert_eq!(second.name(), original_name);
    assert_eq!(other.meta(), Some(serde_json::json!({"old":true})));
    assert_eq!(balance(&other), "0");
}

#[laravel::test(app = crate::support::create_app)]
async fn invalid_second_projection_rolls_back_the_whole_batch(_app: laravel::Application) {
    let first = UserFactory::create().await.unwrap().wallet().await.unwrap();
    let second = UserFactory::create().await.unwrap().wallet().await.unwrap();
    first.save_quietly().await.unwrap();
    second.save_quietly().await.unwrap();
    let old_name = first.name();
    let repo = laravel::resolve::<WalletRepository>().await.unwrap();
    assert!(
        repo.update_balances(
            vec![(key(&first), 10.into()), (key(&second), 20.into())],
            vec![
                (
                    key(&first),
                    vec![("name".into(), A::Text("must roll back".into()))]
                ),
                (key(&second), vec![("name".into(), A::Null)]),
            ]
        )
        .await
        .is_err()
    );
    first.refresh().await.unwrap();
    second.refresh().await.unwrap();
    assert_eq!(first.name(), old_name);
    assert_eq!(balance(&first), "0");
    assert_eq!(balance(&second), "0");
}

#[laravel::test(app = crate::support::create_app)]
async fn default_query_updates_only_its_key_and_resave_retains_json(_app: laravel::Application) {
    let wallet = UserFactory::create().await.unwrap().wallet().await.unwrap();
    wallet.save_quietly().await.unwrap();
    assert_eq!(
        wallet
            .new_query()
            .where_key(wallet.key())
            .update(serde_json::json!({"balance":"37","meta":"{\"retained\":true}"}))
            .await
            .unwrap(),
        1
    );
    wallet.refresh().await.unwrap();
    assert_eq!(balance(&wallet), "37");
    assert!(matches!(wallet.raw_original("meta"), Some(A::Text(_))));
    wallet.set_name("Renamed").unwrap();
    wallet.save_quietly().await.unwrap();
    wallet.refresh().await.unwrap();
    assert_eq!(wallet.meta(), Some(serde_json::json!({"retained":true})));
    assert_eq!(wallet.name(), "Renamed");
    assert_eq!(
        Wallet::query()
            .where_key(None)
            .update(serde_json::json!({"name":"nobody"}))
            .await
            .unwrap(),
        0
    );
}

#[laravel::test(app = crate::support::create_app)]
async fn force_deleted_wallet_resave_preserves_key_and_ledger_links(_app: laravel::Application) {
    let wallet = UserFactory::create().await.unwrap().wallet().await.unwrap();
    wallet.deposit(37, None, true).await.unwrap();
    let original = key(&wallet);
    let uuid = wallet.uuid();
    assert!(wallet.force_delete().await.unwrap());
    assert!(!wallet.exists());
    wallet.set_name("Reopened").unwrap();
    assert!(wallet.save().await.unwrap());
    assert_eq!(key(&wallet), original);
    wallet.refresh().await.unwrap();
    assert_eq!(wallet.uuid(), uuid);
    assert_eq!(wallet.name(), "Reopened");
    // The pinned SQLite test host disables FK enforcement. On the server
    // backends the same force delete cascades to the original deposit.
    let (rows, expected) = match laravel::db::default_connection().unwrap().driver() {
        laravel::db::Driver::Sqlite => (1, "37"),
        _ => (0, "0"),
    };
    assert_eq!(
        wallet
            .wallet_transactions()
            .await
            .unwrap()
            .count()
            .await
            .unwrap(),
        rows
    );
    assert_eq!(balance(&wallet), expected);
    assert_eq!(wallet.available_balance().await.unwrap(), expected);
    assert_eq!(wallet.balance().await.unwrap(), expected);
}

#[laravel::test(app = crate::support::create_app)]
async fn occupied_deleted_wallet_key_rejects_resave_without_overwriting(
    _app: laravel::Application,
) {
    let wallet = UserFactory::create().await.unwrap().wallet().await.unwrap();
    wallet.save().await.unwrap();
    let original = key(&wallet);
    assert!(wallet.force_delete().await.unwrap());
    let other = UserFactory::create().await.unwrap().wallet().await.unwrap();
    other.save().await.unwrap();
    let other_uuid = other.uuid();
    assert_eq!(
        other
            .new_query()
            .where_key(other.key())
            .update(serde_json::json!({"id":original}))
            .await
            .unwrap(),
        1
    );
    assert!(wallet.save().await.is_err());
    assert!(!wallet.exists());
    assert_eq!(key(&wallet), original);
    assert_eq!(
        jwallet::persistence::find_wallet_by_id(wallet.key().as_ref())
            .await
            .unwrap()
            .unwrap()
            .uuid(),
        other_uuid
    );
}

#[laravel::test(app = crate::support::create_app)]
async fn deleted_wallet_cannot_claim_another_owner_or_uuid(_app: laravel::Application) {
    let wallet = UserFactory::create().await.unwrap().wallet().await.unwrap();
    wallet.save().await.unwrap();
    let original = wallet.key();
    assert!(wallet.force_delete().await.unwrap());
    let other = UserFactory::create().await.unwrap().wallet().await.unwrap();
    wallet.set_uuid(other.uuid()).unwrap();
    assert!(wallet.save().await.is_err());
    assert!(!wallet.exists());
    assert!(
        jwallet::persistence::find_wallet_by_id(original.as_ref())
            .await
            .unwrap()
            .is_none()
    );
}

#[laravel::test(app = crate::support::create_app)]
async fn resave_after_ledger_removal_cannot_resurrect_the_cached_balance(
    _app: laravel::Application,
) {
    let wallet = UserFactory::create().await.unwrap().wallet().await.unwrap();
    wallet.deposit(37, None, true).await.unwrap();
    let id = wallet.key();
    assert!(wallet.force_delete().await.unwrap());
    wallet
        .transactions()
        .await
        .unwrap()
        .where_wallet_id(id.clone())
        .delete()
        .await
        .unwrap();
    assert!(wallet.save().await.unwrap());
    assert_eq!(wallet.key(), id);
    assert_eq!(wallet.available_balance().await.unwrap(), "0");
    assert_eq!(
        jwallet::persistence::read_balance(&wallet).await.unwrap(),
        "0"
    );
    assert_eq!(wallet.balance().await.unwrap(), "0");
    assert!(wallet.withdraw(1, None, true).await.is_err());
}

#[laravel::test(app = crate::support::create_app)]
async fn integrity_stale_wallet_cannot_modify_reused_key(_app: laravel::Application) {
    let wallet = UserFactory::create().await.unwrap().wallet().await.unwrap();
    wallet.save().await.unwrap();
    let other = UserFactory::create().await.unwrap().wallet().await.unwrap();
    assert_eq!(
        wallet
            .new_query()
            .where_key(wallet.key())
            .update(serde_json::json!({"uuid":other.uuid()}))
            .await
            .unwrap(),
        1
    );
    wallet
        .record_state()
        .unwrap()
        .set_attribute("name", A::Text("stale".to_owned()));
    assert!(wallet.save().await.is_err());
    assert!(jwallet::persistence::read_balance(&wallet).await.is_err());
    assert!(
        jwallet::persistence::write_balance(&wallet, "42")
            .await
            .is_err()
    );
    assert!(!wallet.force_delete().await.unwrap());
    let fresh = jwallet::persistence::find_wallet_by_id(wallet.key().as_ref())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(fresh.uuid(), other.uuid());
    assert_ne!(fresh.name(), "stale");
    assert_eq!(balance(&fresh), "0");
}

#[laravel::test(app = crate::support::create_app)]
async fn integrity_stale_owner_cannot_delete_or_debit_reassigned_wallet(
    _app: laravel::Application,
) {
    let user = UserFactory::create().await.unwrap();
    user.deposit(50).await.unwrap();
    let wallet = user.wallet().await.unwrap();
    let tables = jwallet::persistence::tables();
    laravel::db::table(tables.physical(&tables.wallet))
        .filter(laravel::db::col("id").eq(key(&wallet)))
        .update(laravel::db::values! {holder_id: 990045_i64})
        .await
        .unwrap();
    assert!(wallet.withdraw(5, None, true).await.is_err());
    assert!(!wallet.force_delete().await.unwrap());
    let fresh = jwallet::persistence::find_wallet_by_id(wallet.key().as_ref())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(balance(&fresh), "50");
}
