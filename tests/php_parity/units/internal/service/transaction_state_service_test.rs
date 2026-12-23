// Ported from bavix/laravel-wallet (MIT), commit 8d1b74ba3d24e98821fe4391633b7d910a91159a.
// Source: tests/Units/Internal/Service/TransactionStateServiceTest.php.
use jwallet::ErrorKind;
use jwallet::state::{StateEntry, StateFields, StateSnapshot, TransactionStateService, WalletKey};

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

fn entry<'a>(snapshot: &'a StateSnapshot, uuid: &str) -> &'a StateEntry {
    &snapshot
        .iter()
        .find(|(candidate, _)| candidate == uuid)
        .expect("expected state entry")
        .1
}

#[test]
fn test_push_and_has() {
    let mut service = TransactionStateService::new();
    assert!(!service.has("u1"));
    service.push(
        "u1",
        WalletKey::Integer(1),
        fields(&[("balance", "0")]),
        fields(&[("balance", "10")]),
    );
    assert!(service.has("u1"));
}

#[test]
fn test_before_returns_state() {
    let mut service = TransactionStateService::new();
    service.push(
        "u1",
        WalletKey::Integer(1),
        fields(&[("balance", "0")]),
        fields(&[("balance", "10")]),
    );
    assert_eq!(service.before("u1").unwrap(), fields(&[("balance", "0")]));
}

#[test]
fn test_after_returns_state() {
    let mut service = TransactionStateService::new();
    service.push(
        "u1",
        WalletKey::Integer(1),
        fields(&[("balance", "0")]),
        fields(&[("balance", "10")]),
    );
    assert_eq!(service.after("u1").unwrap(), fields(&[("balance", "10")]));
}

#[test]
fn test_before_throws_for_missing_uuid() {
    let service = TransactionStateService::new();
    assert_eq!(
        service.before("nonexistent").unwrap_err().kind(),
        ErrorKind::StateNotFound
    );
}

#[test]
fn test_after_throws_for_missing_uuid() {
    let service = TransactionStateService::new();
    assert_eq!(
        service.after("nonexistent").unwrap_err().kind(),
        ErrorKind::StateNotFound
    );
}

#[test]
fn test_custom_state_fields() {
    let mut service = TransactionStateService::new();
    service.push(
        "u1",
        WalletKey::Integer(1),
        fields(&[("balance", "0"), ("held_balance", "5"), ("frozen", "3")]),
        fields(&[("balance", "10"), ("held_balance", "5"), ("frozen", "0")]),
    );
    let before = service.before("u1").unwrap();
    let after = service.after("u1").unwrap();
    assert_eq!(field(&before, "balance"), "0");
    assert_eq!(field(&before, "held_balance"), "5");
    assert_eq!(field(&before, "frozen"), "3");
    assert_eq!(field(&after, "balance"), "10");
    assert_eq!(field(&after, "held_balance"), "5");
    assert_eq!(field(&after, "frozen"), "0");
}

#[test]
fn test_multiple_entries() {
    let mut service = TransactionStateService::new();
    service.push(
        "u1",
        WalletKey::Integer(1),
        fields(&[("balance", "0")]),
        fields(&[("balance", "10")]),
    );
    service.push(
        "u2",
        WalletKey::Integer(1),
        fields(&[("balance", "10")]),
        fields(&[("balance", "25")]),
    );
    service.push(
        "u3",
        WalletKey::Integer(2),
        fields(&[("balance", "0")]),
        fields(&[("balance", "50")]),
    );
    assert!(service.has("u1"));
    assert!(service.has("u2"));
    assert!(service.has("u3"));
    assert!(!service.has("u4"));
    assert_eq!(field(&service.before("u1").unwrap(), "balance"), "0");
    assert_eq!(field(&service.before("u2").unwrap(), "balance"), "10");
    assert_eq!(field(&service.before("u3").unwrap(), "balance"), "0");
}

#[test]
fn test_snapshot_captures_all_entries() {
    let mut service = TransactionStateService::new();
    service.push(
        "u1",
        WalletKey::Integer(1),
        fields(&[("balance", "0")]),
        fields(&[("balance", "10")]),
    );
    service.push(
        "u2",
        WalletKey::Integer(2),
        fields(&[("balance", "0")]),
        fields(&[("balance", "20")]),
    );
    let snapshot = service.snapshot();
    assert_eq!(snapshot.len(), 2);
    assert_eq!(entry(&snapshot, "u1").wallet_id, WalletKey::Integer(1));
    assert_eq!(entry(&snapshot, "u1").before, fields(&[("balance", "0")]));
    assert_eq!(entry(&snapshot, "u1").after, fields(&[("balance", "10")]));
    assert_eq!(entry(&snapshot, "u2").wallet_id, WalletKey::Integer(2));
}

#[test]
fn test_rollback_restores_state() {
    let mut service = TransactionStateService::new();
    service.push(
        "u1",
        WalletKey::Integer(1),
        fields(&[("balance", "0")]),
        fields(&[("balance", "10")]),
    );
    let snapshot = service.snapshot();
    service.push(
        "u2",
        WalletKey::Integer(2),
        fields(&[("balance", "0")]),
        fields(&[("balance", "20")]),
    );
    service.push(
        "u3",
        WalletKey::Integer(1),
        fields(&[("balance", "10")]),
        fields(&[("balance", "15")]),
    );
    assert!(service.has("u2"));
    assert!(service.has("u3"));
    service.rollback(snapshot);
    assert!(service.has("u1"));
    assert!(!service.has("u2"));
    assert!(!service.has("u3"));
    assert_eq!(field(&service.before("u1").unwrap(), "balance"), "0");
    assert_eq!(field(&service.after("u1").unwrap(), "balance"), "10");
}

#[test]
fn test_rollback_to_empty_snapshot() {
    let mut service = TransactionStateService::new();
    service.push(
        "u1",
        WalletKey::Integer(1),
        fields(&[("balance", "0")]),
        fields(&[("balance", "10")]),
    );
    let empty_snapshot = vec![];
    service.rollback(empty_snapshot);
    assert!(!service.has("u1"));
}

#[test]
fn test_reset_clears_all() {
    let mut service = TransactionStateService::new();
    service.push(
        "u1",
        WalletKey::Integer(1),
        fields(&[("balance", "0")]),
        fields(&[("balance", "10")]),
    );
    service.push(
        "u2",
        WalletKey::Integer(2),
        fields(&[("balance", "0")]),
        fields(&[("balance", "20")]),
    );
    service.reset();
    assert!(!service.has("u1"));
    assert!(!service.has("u2"));
    assert_eq!(service.snapshot(), vec![]);
}

#[test]
fn test_snapshot_after_reset_is_empty() {
    let mut service = TransactionStateService::new();
    service.push(
        "u1",
        WalletKey::Integer(1),
        fields(&[("balance", "0")]),
        fields(&[("balance", "10")]),
    );
    service.reset();
    assert_eq!(service.snapshot(), vec![]);
}

#[test]
fn test_multiple_snapshots_with_rollback_chaining() {
    let mut service = TransactionStateService::new();
    service.push(
        "u1",
        WalletKey::Integer(1),
        fields(&[("balance", "0")]),
        fields(&[("balance", "10")]),
    );
    let snap1 = service.snapshot();
    service.push(
        "u2",
        WalletKey::Integer(1),
        fields(&[("balance", "10")]),
        fields(&[("balance", "25")]),
    );
    let snap2 = service.snapshot();
    service.push(
        "u3",
        WalletKey::Integer(1),
        fields(&[("balance", "25")]),
        fields(&[("balance", "30")]),
    );
    assert_eq!(service.snapshot().len(), 3);
    service.rollback(snap2);
    assert_eq!(service.snapshot().len(), 2);
    assert_eq!(field(&service.after("u2").unwrap(), "balance"), "25");
    service.rollback(snap1);
    assert_eq!(service.snapshot().len(), 1);
    assert!(!service.has("u2"));
    assert_eq!(field(&service.after("u1").unwrap(), "balance"), "10");
}

#[test]
fn test_push_overwrites_same_uuid() {
    let mut service = TransactionStateService::new();
    service.push(
        "u1",
        WalletKey::Integer(1),
        fields(&[("balance", "0")]),
        fields(&[("balance", "10")]),
    );
    service.push(
        "u1",
        WalletKey::Integer(1),
        fields(&[("balance", "5")]),
        fields(&[("balance", "15")]),
    );
    assert_eq!(field(&service.before("u1").unwrap(), "balance"), "5");
    assert_eq!(field(&service.after("u1").unwrap(), "balance"), "15");
}
