// Ported from bavix/laravel-wallet (MIT), commit 8d1b74ba3d24e98821fe4391633b7d910a91159a.
// Source: tests/Units/Domain/StateContextTest.php; this tracker is deliberately opt-in.

use crate::support::php_wallet_key_int;
use jwallet::ErrorKind;
use jwallet::regulator::RegulatorService;
use jwallet::state::{StateFields, TransactionStateService, WalletKey};

fn fields(values: &[(&str, &str)]) -> StateFields {
    values
        .iter()
        .map(|(key, value)| ((*key).to_owned(), (*value).to_owned()))
        .collect()
}

fn field<'a>(values: &'a StateFields, key: &str) -> &'a str {
    values
        .iter()
        .find(|(candidate, _)| candidate == key)
        .expect("expected state field")
        .1
        .as_str()
}

async fn state_setup() -> (
    TransactionStateService,
    laravel::container::Inject<RegulatorService>,
) {
    let state = TransactionStateService::new();
    let regulator = laravel::resolve::<RegulatorService>().await.unwrap();
    (state, regulator)
}

#[laravel::test(app = crate::support::create_app)]
async fn test_basic_state_tracking(_app: laravel::Application) {
    let fixtures = crate::support::fixture_inputs::begin_case(
        "Bavix\\Wallet\\Test\\Units\\Domain\\StateContextTest::test_basic_state_tracking",
    )
    .await
    .unwrap();
    let (mut state, regulator) = state_setup().await;
    let buyer = fixtures.buyer().await.unwrap();
    let wallet = buyer.wallet().await.unwrap();
    let wallet_id = php_wallet_key_int(wallet.key());
    let balance = regulator.amount(&wallet).await.unwrap();
    state.push(
        "test-1",
        WalletKey::Integer(wallet_id),
        fields(&[("balance", &balance)]),
        fields(&[("balance", &balance)]),
    );
    assert!(state.has("test-1"));
    assert_eq!(state.before("test-1").unwrap(), fields(&[("balance", "0")]));
    fixtures.finish().unwrap();
}

#[laravel::test(app = crate::support::create_app)]
async fn test_state_tracking_sequence(_app: laravel::Application) {
    let fixtures = crate::support::fixture_inputs::begin_case(
        "Bavix\\Wallet\\Test\\Units\\Domain\\StateContextTest::test_state_tracking_sequence",
    )
    .await
    .unwrap();
    let (mut state, _regulator) = state_setup().await;
    let buyer = fixtures.buyer().await.unwrap();
    let wallet = buyer.wallet().await.unwrap();
    let wallet_id = php_wallet_key_int(wallet.key());
    state.push(
        "seq-1",
        WalletKey::Integer(wallet_id),
        fields(&[("balance", "0")]),
        fields(&[("balance", "10")]),
    );
    state.push(
        "seq-2",
        WalletKey::Integer(wallet_id),
        fields(&[("balance", "10")]),
        fields(&[("balance", "30")]),
    );
    state.push(
        "seq-3",
        WalletKey::Integer(wallet_id),
        fields(&[("balance", "30")]),
        fields(&[("balance", "35")]),
    );
    assert_eq!(state.before("seq-1").unwrap(), fields(&[("balance", "0")]));
    assert_eq!(state.before("seq-2").unwrap(), fields(&[("balance", "10")]));
    assert_eq!(state.before("seq-3").unwrap(), fields(&[("balance", "30")]));
    assert_eq!(state.after("seq-1").unwrap(), fields(&[("balance", "10")]));
    assert_eq!(state.after("seq-2").unwrap(), fields(&[("balance", "30")]));
    assert_eq!(state.after("seq-3").unwrap(), fields(&[("balance", "35")]));
    fixtures.finish().unwrap();
}

#[laravel::test(app = crate::support::create_app)]
async fn test_rollback_clears_state(_app: laravel::Application) {
    let fixtures = crate::support::fixture_inputs::begin_case(
        "Bavix\\Wallet\\Test\\Units\\Domain\\StateContextTest::test_rollback_clears_state",
    )
    .await
    .unwrap();
    let (mut state, _regulator) = state_setup().await;
    let buyer = fixtures.buyer().await.unwrap();
    let wallet = buyer.wallet().await.unwrap();
    let wallet_id = php_wallet_key_int(wallet.key());
    state.push(
        "rb-1",
        WalletKey::Integer(wallet_id),
        fields(&[("balance", "0")]),
        fields(&[("balance", "100")]),
    );
    let snapshot = state.snapshot();
    assert_eq!(snapshot.len(), 1);
    state.push(
        "rb-2",
        WalletKey::Integer(wallet_id),
        fields(&[("balance", "100")]),
        fields(&[("balance", "150")]),
    );
    assert_eq!(state.snapshot().len(), 2);
    state.rollback(snapshot);
    assert_eq!(state.snapshot().len(), 1);
    assert!(state.has("rb-1"));
    assert!(!state.has("rb-2"));
    fixtures.finish().unwrap();
}

#[laravel::test(app = crate::support::create_app)]
async fn test_reset_clears_all_state(_app: laravel::Application) {
    let fixtures = crate::support::fixture_inputs::begin_case(
        "Bavix\\Wallet\\Test\\Units\\Domain\\StateContextTest::test_reset_clears_all_state",
    )
    .await
    .unwrap();
    let (mut state, _regulator) = state_setup().await;
    let buyer = fixtures.buyer().await.unwrap();
    let wallet = buyer.wallet().await.unwrap();
    let wallet_id = php_wallet_key_int(wallet.key());
    state.push(
        "reset-1",
        WalletKey::Integer(wallet_id),
        fields(&[("balance", "0")]),
        fields(&[("balance", "10")]),
    );
    state.push(
        "reset-2",
        WalletKey::Integer(wallet_id),
        fields(&[("balance", "10")]),
        fields(&[("balance", "20")]),
    );
    assert_eq!(state.snapshot().len(), 2);
    state.reset();
    assert!(!state.has("reset-1"));
    assert!(!state.has("reset-2"));
    assert_eq!(state.snapshot(), vec![]);
    fixtures.finish().unwrap();
}

#[laravel::test(app = crate::support::create_app)]
async fn test_no_state_leakage_between_separate_wallets(_app: laravel::Application) {
    let fixtures = crate::support::fixture_inputs::begin_case(
        "Bavix\\Wallet\\Test\\Units\\Domain\\StateContextTest::test_no_state_leakage_between_separate_wallets",
    )
    .await
    .unwrap();
    let (mut state, _regulator) = state_setup().await;
    let buyer1 = fixtures.buyer().await.unwrap();
    let buyer2 = fixtures.buyer().await.unwrap();
    let wallet1 = buyer1.wallet().await.unwrap();
    let wallet1_id = php_wallet_key_int(wallet1.key());
    let wallet2 = buyer2.wallet().await.unwrap();
    let wallet2_id = php_wallet_key_int(wallet2.key());
    state.push(
        "batch1",
        WalletKey::Integer(wallet1_id),
        fields(&[("balance", "0")]),
        fields(&[("balance", "100")]),
    );
    assert!(state.has("batch1"));
    state.reset();
    state.push(
        "batch2",
        WalletKey::Integer(wallet2_id),
        fields(&[("balance", "0")]),
        fields(&[("balance", "200")]),
    );
    assert!(!state.has("batch1"));
    assert!(state.has("batch2"));
    fixtures.finish().unwrap();
}

#[laravel::test(app = crate::support::create_app)]
async fn test_snapshot_preserves_original_state(_app: laravel::Application) {
    let fixtures = crate::support::fixture_inputs::begin_case(
        "Bavix\\Wallet\\Test\\Units\\Domain\\StateContextTest::test_snapshot_preserves_original_state",
    )
    .await
    .unwrap();
    let (mut state, _regulator) = state_setup().await;
    let buyer = fixtures.buyer().await.unwrap();
    let wallet = buyer.wallet().await.unwrap();
    let wallet_id = php_wallet_key_int(wallet.key());
    state.push(
        "snap-1",
        WalletKey::Integer(wallet_id),
        fields(&[("balance", "0")]),
        fields(&[("balance", "50")]),
    );
    let original_snapshot = state.snapshot();
    state.push(
        "snap-2",
        WalletKey::Integer(wallet_id),
        fields(&[("balance", "50")]),
        fields(&[("balance", "75")]),
    );
    state.rollback(original_snapshot);
    assert!(state.has("snap-1"));
    assert!(!state.has("snap-2"));
    fixtures.finish().unwrap();
}

#[laravel::test(app = crate::support::create_app)]
async fn test_custom_fields_supported(_app: laravel::Application) {
    let fixtures = crate::support::fixture_inputs::begin_case(
        "Bavix\\Wallet\\Test\\Units\\Domain\\StateContextTest::test_custom_fields_supported",
    )
    .await
    .unwrap();
    let (mut state, _regulator) = state_setup().await;
    let buyer = fixtures.buyer().await.unwrap();
    let wallet = buyer.wallet().await.unwrap();
    let wallet_id = php_wallet_key_int(wallet.key());
    state.push(
        "custom",
        WalletKey::Integer(wallet_id),
        fields(&[("balance", "100"), ("held_balance", "50"), ("frozen", "0")]),
        fields(&[("balance", "150"), ("held_balance", "50"), ("frozen", "0")]),
    );
    let before = state.before("custom").unwrap();
    let after = state.after("custom").unwrap();
    assert_eq!(field(&before, "balance"), "100");
    assert_eq!(field(&before, "held_balance"), "50");
    assert_eq!(field(&before, "frozen"), "0");
    assert_eq!(field(&after, "balance"), "150");
    assert_eq!(field(&after, "held_balance"), "50");
    assert_eq!(field(&after, "frozen"), "0");
    fixtures.finish().unwrap();
}

#[laravel::test(app = crate::support::create_app)]
async fn test_empty_state_throws_on_missing_uuid(_app: laravel::Application) {
    let fixtures = crate::support::fixture_inputs::begin_case(
        "Bavix\\Wallet\\Test\\Units\\Domain\\StateContextTest::test_empty_state_throws_on_missing_uuid",
    )
    .await
    .unwrap();
    let (state, _regulator) = state_setup().await;
    assert_eq!(
        state.before("nonexistent").unwrap_err().kind(),
        ErrorKind::StateNotFound
    );
    fixtures.finish().unwrap();
}

#[laravel::test(app = crate::support::create_app)]
async fn test_multiple_rollbacks_chain(_app: laravel::Application) {
    let fixtures = crate::support::fixture_inputs::begin_case(
        "Bavix\\Wallet\\Test\\Units\\Domain\\StateContextTest::test_multiple_rollbacks_chain",
    )
    .await
    .unwrap();
    let (mut state, _regulator) = state_setup().await;
    let buyer = fixtures.buyer().await.unwrap();
    let wallet = buyer.wallet().await.unwrap();
    let wallet_id = php_wallet_key_int(wallet.key());
    state.push(
        "chain-1",
        WalletKey::Integer(wallet_id),
        fields(&[("balance", "0")]),
        fields(&[("balance", "10")]),
    );
    let snap1 = state.snapshot();
    state.push(
        "chain-2",
        WalletKey::Integer(wallet_id),
        fields(&[("balance", "10")]),
        fields(&[("balance", "25")]),
    );
    let snap2 = state.snapshot();
    state.push(
        "chain-3",
        WalletKey::Integer(wallet_id),
        fields(&[("balance", "25")]),
        fields(&[("balance", "30")]),
    );
    assert_eq!(state.snapshot().len(), 3);
    state.rollback(snap2);
    assert!(state.has("chain-2"));
    assert!(!state.has("chain-3"));
    state.rollback(snap1);
    assert!(state.has("chain-1"));
    assert!(!state.has("chain-2"));
    fixtures.finish().unwrap();
}
