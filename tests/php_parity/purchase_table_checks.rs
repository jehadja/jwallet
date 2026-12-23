//! Typed Purchase metadata supplemental checks; original coverage is accounted separately.
use jwallet::{config::WalletPurchaseConfig, models::Purchase};

#[test]
fn configuration_clones_share_live_input() {
    let input = WalletPurchaseConfig::new(Some("before".into()));
    let alias = input.clone();
    assert_eq!(alias.configured_table().as_deref(), Some("before"));
    input.set_table(Some("after".into()));
    assert_eq!(alias.configured_table().as_deref(), Some("after"));
    alias.set_table(None);
    assert_eq!(input.configured_table(), None);
}

#[test]
fn independently_constructed_inputs_are_isolated() {
    let first = WalletPurchaseConfig::new(None);
    let second = WalletPurchaseConfig::new(None);
    first.set_table(Some("first_only".into()));
    assert_eq!(first.configured_table().as_deref(), Some("first_only"));
    assert_eq!(second.configured_table(), None);
}

async fn configured() -> laravel::container::Inject<WalletPurchaseConfig> {
    laravel::resolve::<WalletPurchaseConfig>().await.unwrap()
}

async fn purchase() -> laravel::container::Inject<Purchase> {
    laravel::resolve::<Purchase>().await.unwrap()
}

#[laravel::test(app=crate::support::create_app)]
async fn runnable_empty_string_readiness(_app: laravel::Application) {
    configured().await.set_table(Some(String::new()));
    let result: String = purchase().await.get_table();
    assert_eq!(result, "");
}

#[laravel::test(app=crate::support::create_app)]
async fn missing_key_uses_model_fallback(_app: laravel::Application) {
    configured().await.set_table(None);
    assert_eq!(purchase().await.get_table(), "wallet_purchases");
}

#[laravel::test(app=crate::support::create_app)]
async fn custom_name_is_returned_literally(_app: laravel::Application) {
    configured()
        .await
        .set_table(Some("custom_before_first".into()));
    assert_eq!(purchase().await.get_table(), "custom_before_first");
}

#[laravel::test(app=crate::support::create_app)]
async fn construct_change_first_get_reads_live_input(_app: laravel::Application) {
    let model = purchase().await;
    configured()
        .await
        .set_table(Some("custom_before_first".into()));
    assert_eq!(model.get_table(), "custom_before_first");
}

#[laravel::test(app=crate::support::create_app)]
async fn nonempty_cached_name_survives_configuration_change(_app: laravel::Application) {
    let input = configured().await;
    input.set_table(Some("custom_before_first".into()));
    let model = purchase().await;
    assert_eq!(model.get_table(), "custom_before_first");
    input.set_table(Some("custom_after_first".into()));
    assert_eq!(model.get_table(), "custom_before_first");
}

#[laravel::test(app=crate::support::create_app)]
async fn transient_models_have_independent_caches(_app: laravel::Application) {
    let input = configured().await;
    input.set_table(Some("custom_before_first".into()));
    let old = purchase().await;
    assert_eq!(old.get_table(), "custom_before_first");
    input.set_table(Some("custom_after_first".into()));
    let fresh = purchase().await;
    assert!(!std::ptr::eq::<Purchase>(&*old, &*fresh));
    assert_eq!(fresh.get_table(), "custom_after_first");
    assert_eq!(old.get_table(), "custom_before_first");
}

#[laravel::test(app=crate::support::create_app)]
async fn explicit_instance_override_bypasses_configuration(_app: laravel::Application) {
    let model = purchase().await;
    let returned = model.set_table(Some("explicit".into()));
    assert!(std::ptr::eq::<Purchase>(&*model, returned));
    assert_eq!(model.get_table(), "explicit");
}

#[laravel::test(app=crate::support::create_app)]
async fn empty_instance_reset_reads_current_configuration(_app: laravel::Application) {
    let model = purchase().await;
    model.set_table(Some("explicit".into()));
    assert_eq!(model.get_table(), "explicit");
    configured()
        .await
        .set_table(Some("custom_after_first".into()));
    model.set_table(Some(String::new()));
    assert_eq!(model.get_table(), "custom_after_first");
}

#[laravel::test(app=crate::support::create_app)]
async fn null_instance_reset_reads_current_configuration(_app: laravel::Application) {
    let model = purchase().await;
    model.set_table(Some("explicit".into()));
    assert_eq!(model.get_table(), "explicit");
    configured()
        .await
        .set_table(Some("after_null_reset".into()));
    model.set_table(None);
    assert_eq!(model.get_table(), "after_null_reset");
}

#[laravel::test(app=crate::support::create_app)]
async fn empty_config_name_is_reread_on_next_get(_app: laravel::Application) {
    let input = configured().await;
    input.set_table(Some(String::new()));
    let model = purchase().await;
    assert_eq!(model.get_table(), "");
    input.set_table(Some("after_empty".into()));
    assert_eq!(model.get_table(), "after_empty");
}

#[laravel::test(app=crate::support::create_app)]
async fn literal_zero_is_nonempty_and_stays_cached(_app: laravel::Application) {
    let input = configured().await;
    input.set_table(Some("0".into()));
    let model = purchase().await;
    assert_eq!(model.get_table(), "0");
    input.set_table(Some("after_zero".into()));
    assert_eq!(model.get_table(), "0");
}

#[test]
fn standalone_default_model_uses_its_own_default_input() {
    assert_eq!(
        WalletPurchaseConfig::default()
            .configured_table()
            .as_deref(),
        Some("wallet_purchases")
    );
    assert_eq!(Purchase::default().get_table(), "wallet_purchases");
}
