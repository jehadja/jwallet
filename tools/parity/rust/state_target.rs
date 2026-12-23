//! Generated from source-reviewed standalone tests; original expectations preserved.
#[path = "state_observer.rs"]
mod observer;
mod originals {
    // Ported from bavix/laravel-wallet (MIT), commit 8d1b74ba3d24e98821fe4391633b7d910a91159a.
    // Source: tests/Units/Internal/Service/TransactionStateServiceTest.php.
    use jwallet::ErrorKind;
    use jwallet::state::{
        StateEntry, StateFields, StateSnapshot, TransactionStateService, WalletKey,
    };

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
        let __recorder = crate::observer::Recorder::new(
            "Bavix\\Wallet\\Test\\Units\\Internal\\Service\\TransactionStateServiceTest::test_push_and_has",
        );
        let __guard = crate::observer::Guard::new(__recorder.clone());

        let mut service =
            crate::observer::ObservedState::new(TransactionStateService::new(), __recorder.clone());
        crate::observer::observed_bool!(
            &*__recorder,
            "Bavix\\Wallet\\Test\\Units\\Internal\\Service\\TransactionStateServiceTest::test_push_and_has::checkpoint:1",
            service.has("u1"),
            false
        );
        service.push(
            "u1",
            WalletKey::Integer(1),
            fields(&[("balance", "0")]),
            fields(&[("balance", "10")]),
        );
        crate::observer::observed_bool!(
            &*__recorder,
            "Bavix\\Wallet\\Test\\Units\\Internal\\Service\\TransactionStateServiceTest::test_push_and_has::checkpoint:2",
            service.has("u1"),
            true
        );
    }
    #[test]
    fn test_before_returns_state() {
        let __recorder = crate::observer::Recorder::new(
            "Bavix\\Wallet\\Test\\Units\\Internal\\Service\\TransactionStateServiceTest::test_before_returns_state",
        );
        let __guard = crate::observer::Guard::new(__recorder.clone());

        let mut service =
            crate::observer::ObservedState::new(TransactionStateService::new(), __recorder.clone());
        service.push(
            "u1",
            WalletKey::Integer(1),
            fields(&[("balance", "0")]),
            fields(&[("balance", "10")]),
        );
        crate::observer::observed_eq!(
            &*__recorder,
            "Bavix\\Wallet\\Test\\Units\\Internal\\Service\\TransactionStateServiceTest::test_before_returns_state::checkpoint:1",
            service.before("u1").unwrap(),
            fields(&[("balance", "0")])
        );
    }
    #[test]
    fn test_after_returns_state() {
        let __recorder = crate::observer::Recorder::new(
            "Bavix\\Wallet\\Test\\Units\\Internal\\Service\\TransactionStateServiceTest::test_after_returns_state",
        );
        let __guard = crate::observer::Guard::new(__recorder.clone());

        let mut service =
            crate::observer::ObservedState::new(TransactionStateService::new(), __recorder.clone());
        service.push(
            "u1",
            WalletKey::Integer(1),
            fields(&[("balance", "0")]),
            fields(&[("balance", "10")]),
        );
        crate::observer::observed_eq!(
            &*__recorder,
            "Bavix\\Wallet\\Test\\Units\\Internal\\Service\\TransactionStateServiceTest::test_after_returns_state::checkpoint:1",
            service.after("u1").unwrap(),
            fields(&[("balance", "10")])
        );
    }
    #[test]
    fn test_before_throws_for_missing_uuid() {
        let __recorder = crate::observer::Recorder::new(
            "Bavix\\Wallet\\Test\\Units\\Internal\\Service\\TransactionStateServiceTest::test_before_throws_for_missing_uuid",
        );
        let __guard = crate::observer::Guard::new(__recorder.clone());

        let service =
            crate::observer::ObservedState::new(TransactionStateService::new(), __recorder.clone());
        crate::observer::observed_eq!(
            &*__recorder,
            "Bavix\\Wallet\\Test\\Units\\Internal\\Service\\TransactionStateServiceTest::test_before_throws_for_missing_uuid::checkpoint:1",
            service.before("nonexistent").unwrap_err().kind(),
            ErrorKind::StateNotFound
        );
    }
    #[test]
    fn test_after_throws_for_missing_uuid() {
        let __recorder = crate::observer::Recorder::new(
            "Bavix\\Wallet\\Test\\Units\\Internal\\Service\\TransactionStateServiceTest::test_after_throws_for_missing_uuid",
        );
        let __guard = crate::observer::Guard::new(__recorder.clone());

        let service =
            crate::observer::ObservedState::new(TransactionStateService::new(), __recorder.clone());
        crate::observer::observed_eq!(
            &*__recorder,
            "Bavix\\Wallet\\Test\\Units\\Internal\\Service\\TransactionStateServiceTest::test_after_throws_for_missing_uuid::checkpoint:1",
            service.after("nonexistent").unwrap_err().kind(),
            ErrorKind::StateNotFound
        );
    }
    #[test]
    fn test_custom_state_fields() {
        let __recorder = crate::observer::Recorder::new(
            "Bavix\\Wallet\\Test\\Units\\Internal\\Service\\TransactionStateServiceTest::test_custom_state_fields",
        );
        let __guard = crate::observer::Guard::new(__recorder.clone());

        let mut service =
            crate::observer::ObservedState::new(TransactionStateService::new(), __recorder.clone());
        service.push(
            "u1",
            WalletKey::Integer(1),
            fields(&[("balance", "0"), ("held_balance", "5"), ("frozen", "3")]),
            fields(&[("balance", "10"), ("held_balance", "5"), ("frozen", "0")]),
        );
        let before = service.before("u1").unwrap();
        let after = service.after("u1").unwrap();
        crate::observer::observed_eq!(
            &*__recorder,
            "Bavix\\Wallet\\Test\\Units\\Internal\\Service\\TransactionStateServiceTest::test_custom_state_fields::checkpoint:1",
            field(&before, "balance"),
            "0"
        );
        crate::observer::observed_eq!(
            &*__recorder,
            "Bavix\\Wallet\\Test\\Units\\Internal\\Service\\TransactionStateServiceTest::test_custom_state_fields::checkpoint:2",
            field(&before, "held_balance"),
            "5"
        );
        crate::observer::observed_eq!(
            &*__recorder,
            "Bavix\\Wallet\\Test\\Units\\Internal\\Service\\TransactionStateServiceTest::test_custom_state_fields::checkpoint:3",
            field(&before, "frozen"),
            "3"
        );
        crate::observer::observed_eq!(
            &*__recorder,
            "Bavix\\Wallet\\Test\\Units\\Internal\\Service\\TransactionStateServiceTest::test_custom_state_fields::checkpoint:4",
            field(&after, "balance"),
            "10"
        );
        crate::observer::observed_eq!(
            &*__recorder,
            "Bavix\\Wallet\\Test\\Units\\Internal\\Service\\TransactionStateServiceTest::test_custom_state_fields::checkpoint:5",
            field(&after, "held_balance"),
            "5"
        );
        crate::observer::observed_eq!(
            &*__recorder,
            "Bavix\\Wallet\\Test\\Units\\Internal\\Service\\TransactionStateServiceTest::test_custom_state_fields::checkpoint:6",
            field(&after, "frozen"),
            "0"
        );
    }
    #[test]
    fn test_multiple_entries() {
        let __recorder = crate::observer::Recorder::new(
            "Bavix\\Wallet\\Test\\Units\\Internal\\Service\\TransactionStateServiceTest::test_multiple_entries",
        );
        let __guard = crate::observer::Guard::new(__recorder.clone());

        let mut service =
            crate::observer::ObservedState::new(TransactionStateService::new(), __recorder.clone());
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
        crate::observer::observed_bool!(
            &*__recorder,
            "Bavix\\Wallet\\Test\\Units\\Internal\\Service\\TransactionStateServiceTest::test_multiple_entries::checkpoint:1",
            service.has("u1"),
            true
        );
        crate::observer::observed_bool!(
            &*__recorder,
            "Bavix\\Wallet\\Test\\Units\\Internal\\Service\\TransactionStateServiceTest::test_multiple_entries::checkpoint:2",
            service.has("u2"),
            true
        );
        crate::observer::observed_bool!(
            &*__recorder,
            "Bavix\\Wallet\\Test\\Units\\Internal\\Service\\TransactionStateServiceTest::test_multiple_entries::checkpoint:3",
            service.has("u3"),
            true
        );
        crate::observer::observed_bool!(
            &*__recorder,
            "Bavix\\Wallet\\Test\\Units\\Internal\\Service\\TransactionStateServiceTest::test_multiple_entries::checkpoint:4",
            service.has("u4"),
            false
        );
        crate::observer::observed_eq!(
            &*__recorder,
            "Bavix\\Wallet\\Test\\Units\\Internal\\Service\\TransactionStateServiceTest::test_multiple_entries::checkpoint:5",
            field(&service.before("u1").unwrap(), "balance"),
            "0"
        );
        crate::observer::observed_eq!(
            &*__recorder,
            "Bavix\\Wallet\\Test\\Units\\Internal\\Service\\TransactionStateServiceTest::test_multiple_entries::checkpoint:6",
            field(&service.before("u2").unwrap(), "balance"),
            "10"
        );
        crate::observer::observed_eq!(
            &*__recorder,
            "Bavix\\Wallet\\Test\\Units\\Internal\\Service\\TransactionStateServiceTest::test_multiple_entries::checkpoint:7",
            field(&service.before("u3").unwrap(), "balance"),
            "0"
        );
    }
    #[test]
    fn test_snapshot_captures_all_entries() {
        let __recorder = crate::observer::Recorder::new(
            "Bavix\\Wallet\\Test\\Units\\Internal\\Service\\TransactionStateServiceTest::test_snapshot_captures_all_entries",
        );
        let __guard = crate::observer::Guard::new(__recorder.clone());

        let mut service =
            crate::observer::ObservedState::new(TransactionStateService::new(), __recorder.clone());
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
        crate::observer::observed_eq!(
            &*__recorder,
            "Bavix\\Wallet\\Test\\Units\\Internal\\Service\\TransactionStateServiceTest::test_snapshot_captures_all_entries::checkpoint:1",
            snapshot.len(),
            2
        );
        crate::observer::observed_eq!(
            &*__recorder,
            "Bavix\\Wallet\\Test\\Units\\Internal\\Service\\TransactionStateServiceTest::test_snapshot_captures_all_entries::checkpoint:2",
            entry(&snapshot, "u1").wallet_id,
            WalletKey::Integer(1)
        );
        crate::observer::observed_eq!(
            &*__recorder,
            "Bavix\\Wallet\\Test\\Units\\Internal\\Service\\TransactionStateServiceTest::test_snapshot_captures_all_entries::checkpoint:3",
            entry(&snapshot, "u1").before,
            fields(&[("balance", "0")])
        );
        crate::observer::observed_eq!(
            &*__recorder,
            "Bavix\\Wallet\\Test\\Units\\Internal\\Service\\TransactionStateServiceTest::test_snapshot_captures_all_entries::checkpoint:4",
            entry(&snapshot, "u1").after,
            fields(&[("balance", "10")])
        );
        crate::observer::observed_eq!(
            &*__recorder,
            "Bavix\\Wallet\\Test\\Units\\Internal\\Service\\TransactionStateServiceTest::test_snapshot_captures_all_entries::checkpoint:5",
            entry(&snapshot, "u2").wallet_id,
            WalletKey::Integer(2)
        );
    }
    #[test]
    fn test_rollback_restores_state() {
        let __recorder = crate::observer::Recorder::new(
            "Bavix\\Wallet\\Test\\Units\\Internal\\Service\\TransactionStateServiceTest::test_rollback_restores_state",
        );
        let __guard = crate::observer::Guard::new(__recorder.clone());

        let mut service =
            crate::observer::ObservedState::new(TransactionStateService::new(), __recorder.clone());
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
        crate::observer::observed_bool!(
            &*__recorder,
            "Bavix\\Wallet\\Test\\Units\\Internal\\Service\\TransactionStateServiceTest::test_rollback_restores_state::checkpoint:1",
            service.has("u2"),
            true
        );
        crate::observer::observed_bool!(
            &*__recorder,
            "Bavix\\Wallet\\Test\\Units\\Internal\\Service\\TransactionStateServiceTest::test_rollback_restores_state::checkpoint:2",
            service.has("u3"),
            true
        );
        service.rollback(snapshot);
        crate::observer::observed_bool!(
            &*__recorder,
            "Bavix\\Wallet\\Test\\Units\\Internal\\Service\\TransactionStateServiceTest::test_rollback_restores_state::checkpoint:3",
            service.has("u1"),
            true
        );
        crate::observer::observed_bool!(
            &*__recorder,
            "Bavix\\Wallet\\Test\\Units\\Internal\\Service\\TransactionStateServiceTest::test_rollback_restores_state::checkpoint:4",
            service.has("u2"),
            false
        );
        crate::observer::observed_bool!(
            &*__recorder,
            "Bavix\\Wallet\\Test\\Units\\Internal\\Service\\TransactionStateServiceTest::test_rollback_restores_state::checkpoint:5",
            service.has("u3"),
            false
        );
        crate::observer::observed_eq!(
            &*__recorder,
            "Bavix\\Wallet\\Test\\Units\\Internal\\Service\\TransactionStateServiceTest::test_rollback_restores_state::checkpoint:6",
            field(&service.before("u1").unwrap(), "balance"),
            "0"
        );
        crate::observer::observed_eq!(
            &*__recorder,
            "Bavix\\Wallet\\Test\\Units\\Internal\\Service\\TransactionStateServiceTest::test_rollback_restores_state::checkpoint:7",
            field(&service.after("u1").unwrap(), "balance"),
            "10"
        );
    }
    #[test]
    fn test_rollback_to_empty_snapshot() {
        let __recorder = crate::observer::Recorder::new(
            "Bavix\\Wallet\\Test\\Units\\Internal\\Service\\TransactionStateServiceTest::test_rollback_to_empty_snapshot",
        );
        let __guard = crate::observer::Guard::new(__recorder.clone());

        let mut service =
            crate::observer::ObservedState::new(TransactionStateService::new(), __recorder.clone());
        service.push(
            "u1",
            WalletKey::Integer(1),
            fields(&[("balance", "0")]),
            fields(&[("balance", "10")]),
        );
        let empty_snapshot = vec![];
        service.rollback(empty_snapshot);
        crate::observer::observed_bool!(
            &*__recorder,
            "Bavix\\Wallet\\Test\\Units\\Internal\\Service\\TransactionStateServiceTest::test_rollback_to_empty_snapshot::checkpoint:1",
            service.has("u1"),
            false
        );
    }
    #[test]
    fn test_reset_clears_all() {
        let __recorder = crate::observer::Recorder::new(
            "Bavix\\Wallet\\Test\\Units\\Internal\\Service\\TransactionStateServiceTest::test_reset_clears_all",
        );
        let __guard = crate::observer::Guard::new(__recorder.clone());

        let mut service =
            crate::observer::ObservedState::new(TransactionStateService::new(), __recorder.clone());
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
        crate::observer::observed_bool!(
            &*__recorder,
            "Bavix\\Wallet\\Test\\Units\\Internal\\Service\\TransactionStateServiceTest::test_reset_clears_all::checkpoint:1",
            service.has("u1"),
            false
        );
        crate::observer::observed_bool!(
            &*__recorder,
            "Bavix\\Wallet\\Test\\Units\\Internal\\Service\\TransactionStateServiceTest::test_reset_clears_all::checkpoint:2",
            service.has("u2"),
            false
        );
        crate::observer::observed_eq!(
            &*__recorder,
            "Bavix\\Wallet\\Test\\Units\\Internal\\Service\\TransactionStateServiceTest::test_reset_clears_all::checkpoint:3",
            service.snapshot(),
            vec![]
        );
    }
    #[test]
    fn test_snapshot_after_reset_is_empty() {
        let __recorder = crate::observer::Recorder::new(
            "Bavix\\Wallet\\Test\\Units\\Internal\\Service\\TransactionStateServiceTest::test_snapshot_after_reset_is_empty",
        );
        let __guard = crate::observer::Guard::new(__recorder.clone());

        let mut service =
            crate::observer::ObservedState::new(TransactionStateService::new(), __recorder.clone());
        service.push(
            "u1",
            WalletKey::Integer(1),
            fields(&[("balance", "0")]),
            fields(&[("balance", "10")]),
        );
        service.reset();
        crate::observer::observed_eq!(
            &*__recorder,
            "Bavix\\Wallet\\Test\\Units\\Internal\\Service\\TransactionStateServiceTest::test_snapshot_after_reset_is_empty::checkpoint:1",
            service.snapshot(),
            vec![]
        );
    }
    #[test]
    fn test_multiple_snapshots_with_rollback_chaining() {
        let __recorder = crate::observer::Recorder::new(
            "Bavix\\Wallet\\Test\\Units\\Internal\\Service\\TransactionStateServiceTest::test_multiple_snapshots_with_rollback_chaining",
        );
        let __guard = crate::observer::Guard::new(__recorder.clone());

        let mut service =
            crate::observer::ObservedState::new(TransactionStateService::new(), __recorder.clone());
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
        crate::observer::observed_eq!(
            &*__recorder,
            "Bavix\\Wallet\\Test\\Units\\Internal\\Service\\TransactionStateServiceTest::test_multiple_snapshots_with_rollback_chaining::checkpoint:1",
            service.snapshot().len(),
            3
        );
        service.rollback(snap2);
        crate::observer::observed_eq!(
            &*__recorder,
            "Bavix\\Wallet\\Test\\Units\\Internal\\Service\\TransactionStateServiceTest::test_multiple_snapshots_with_rollback_chaining::checkpoint:2",
            service.snapshot().len(),
            2
        );
        crate::observer::observed_eq!(
            &*__recorder,
            "Bavix\\Wallet\\Test\\Units\\Internal\\Service\\TransactionStateServiceTest::test_multiple_snapshots_with_rollback_chaining::checkpoint:3",
            field(&service.after("u2").unwrap(), "balance"),
            "25"
        );
        service.rollback(snap1);
        crate::observer::observed_eq!(
            &*__recorder,
            "Bavix\\Wallet\\Test\\Units\\Internal\\Service\\TransactionStateServiceTest::test_multiple_snapshots_with_rollback_chaining::checkpoint:4",
            service.snapshot().len(),
            1
        );
        crate::observer::observed_bool!(
            &*__recorder,
            "Bavix\\Wallet\\Test\\Units\\Internal\\Service\\TransactionStateServiceTest::test_multiple_snapshots_with_rollback_chaining::checkpoint:5",
            service.has("u2"),
            false
        );
        crate::observer::observed_eq!(
            &*__recorder,
            "Bavix\\Wallet\\Test\\Units\\Internal\\Service\\TransactionStateServiceTest::test_multiple_snapshots_with_rollback_chaining::checkpoint:6",
            field(&service.after("u1").unwrap(), "balance"),
            "10"
        );
    }
    #[test]
    fn test_push_overwrites_same_uuid() {
        let __recorder = crate::observer::Recorder::new(
            "Bavix\\Wallet\\Test\\Units\\Internal\\Service\\TransactionStateServiceTest::test_push_overwrites_same_uuid",
        );
        let __guard = crate::observer::Guard::new(__recorder.clone());

        let mut service =
            crate::observer::ObservedState::new(TransactionStateService::new(), __recorder.clone());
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
        crate::observer::observed_eq!(
            &*__recorder,
            "Bavix\\Wallet\\Test\\Units\\Internal\\Service\\TransactionStateServiceTest::test_push_overwrites_same_uuid::checkpoint:1",
            field(&service.before("u1").unwrap(), "balance"),
            "5"
        );
        crate::observer::observed_eq!(
            &*__recorder,
            "Bavix\\Wallet\\Test\\Units\\Internal\\Service\\TransactionStateServiceTest::test_push_overwrites_same_uuid::checkpoint:2",
            field(&service.after("u1").unwrap(), "balance"),
            "15"
        );
    }
}
