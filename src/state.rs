//! Ordered state for the source's standalone custom projection helper.
// Ported from bavix/laravel-wallet (MIT), commit 8d1b74ba3d24e98821fe4391633b7d910a91159a.
// Source: src/Internal/Service/TransactionStateService.php.
use crate::{Error, ErrorKind, ErrorOrigin};
use indexmap::IndexMap;

/// Ordered PHP array-construction entries; duplicate keys retain their first
/// position and last value. Field values are exact strings, never parsed money.
/// Arbitrary PHP bytes and mixed field values are outside this current carrier.
pub type StateFields = Vec<(String, String)>;
/// An owned ordered snapshot. UUID keys use their logical string representation;
/// PHP integer-key coercion is handled by the observation adapter.
pub type StateSnapshot = Vec<(String, StateEntry)>;

#[derive(Clone, Debug, Eq, PartialEq, Hash)]
pub enum WalletKey {
    Integer(i64),
    Text(String),
}
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct StateEntry {
    pub wallet_id: WalletKey,
    pub before: StateFields,
    pub after: StateFields,
}

/// Local owned projection state, without automatic core transaction integration.
#[derive(Default)]
pub struct TransactionStateService {
    entries: IndexMap<String, StateEntry>,
}
impl TransactionStateService {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn has(&self, uuid: &str) -> bool {
        self.entries.contains_key(uuid)
    }
    pub fn push(
        &mut self,
        uuid: &str,
        wallet_id: WalletKey,
        before: StateFields,
        after: StateFields,
    ) {
        self.entries.insert(
            uuid.to_owned(),
            StateEntry {
                wallet_id,
                before: fields_from_php_array(before),
                after: fields_from_php_array(after),
            },
        );
    }
    pub fn before(&self, uuid: &str) -> Result<StateFields, Error> {
        Ok(self.get(uuid)?.before.clone())
    }
    pub fn after(&self, uuid: &str) -> Result<StateFields, Error> {
        Ok(self.get(uuid)?.after.clone())
    }
    pub fn snapshot(&self) -> StateSnapshot {
        self.entries
            .iter()
            .map(|(uuid, entry)| (uuid.clone(), entry.clone()))
            .collect()
    }
    pub fn rollback(&mut self, snapshot: StateSnapshot) {
        self.entries = snapshot
            .into_iter()
            .map(|(uuid, entry)| {
                (
                    uuid,
                    StateEntry {
                        wallet_id: entry.wallet_id,
                        before: fields_from_php_array(entry.before),
                        after: fields_from_php_array(entry.after),
                    },
                )
            })
            .collect();
    }
    pub fn reset(&mut self) {
        self.entries.clear();
    }
    fn get(&self, uuid: &str) -> Result<&StateEntry, Error> {
        self.entries.get(uuid).ok_or_else(|| {
            Error::from_parts(
                ErrorKind::StateNotFound,
                format!("State entry not found: {uuid}"),
                "0",
                ErrorOrigin::Package,
                None,
            )
        })
    }
}

fn fields_from_php_array(fields: StateFields) -> StateFields {
    fields
        .into_iter()
        .collect::<IndexMap<_, _>>()
        .into_iter()
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{ErrorKind, ErrorOrigin};

    fn fields(values: &[(&str, &str)]) -> StateFields {
        values
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect()
    }

    #[test]
    fn fresh_state_is_runnable_and_empty() {
        let service = TransactionStateService::new();
        assert!(!service.has("u1"));
        assert_eq!(service.snapshot(), vec![]);
    }

    // Catches moved overwrite positions, walletId coercion, field reordering,
    // amount parsing and stale before/after replacement.
    #[test]
    fn overwrite_retains_entry_order_and_exact_typed_fields() {
        let mut service = TransactionStateService::new();
        service.push(
            "first",
            WalletKey::Integer(1),
            fields(&[("old", "0")]),
            vec![],
        );
        service.push("second", WalletKey::Text("1".into()), vec![], vec![]);
        service.push(
            "first",
            WalletKey::Text("0001".into()),
            fields(&[("z", "000.00"), ("a", "-0"), ("empty", "")]),
            fields(&[("balance", "1000000000000000000000000000000.1")]),
        );
        assert_eq!(
            service.snapshot(),
            vec![
                (
                    "first".into(),
                    StateEntry {
                        wallet_id: WalletKey::Text("0001".into()),
                        before: fields(&[("z", "000.00"), ("a", "-0"), ("empty", "")]),
                        after: fields(&[("balance", "1000000000000000000000000000000.1")])
                    }
                ),
                (
                    "second".into(),
                    StateEntry {
                        wallet_id: WalletKey::Text("1".into()),
                        before: vec![],
                        after: vec![]
                    }
                ),
            ]
        );
    }

    // Catches aliased mutable getter/snapshot state and snapshots reflecting
    // later pushes instead of their capture time.
    #[test]
    fn returned_fields_and_snapshots_are_isolated_values() {
        let mut service = TransactionStateService::new();
        service.push(
            "u1",
            WalletKey::Integer(1),
            fields(&[("balance", "0")]),
            fields(&[("balance", "10")]),
        );
        let mut before = service.before("u1").unwrap();
        before[0].1 = "local".into();
        let mut modified = service.snapshot();
        modified[0].1.after[0].1 = "local".into();
        assert_eq!(service.before("u1").unwrap(), fields(&[("balance", "0")]));
        assert_eq!(service.after("u1").unwrap(), fields(&[("balance", "10")]));
        let captured = service.snapshot();
        service.push(
            "u1",
            WalletKey::Integer(2),
            fields(&[("balance", "20")]),
            fields(&[("balance", "30")]),
        );
        assert_eq!(
            captured,
            vec![(
                "u1".into(),
                StateEntry {
                    wallet_id: WalletKey::Integer(1),
                    before: fields(&[("balance", "0")]),
                    after: fields(&[("balance", "10")])
                }
            )]
        );
        assert_eq!(service.before("u1").unwrap(), fields(&[("balance", "20")]));
        assert_eq!(service.after("u1").unwrap(), fields(&[("balance", "30")]));
    }

    fn missing(error: Error, uuid: &str) {
        assert_eq!(error.kind(), ErrorKind::StateNotFound);
        assert_eq!(error.message(), format!("State entry not found: {uuid}"));
        assert_eq!(error.code(), "0");
        assert_eq!(error.origin(), ErrorOrigin::Package);
        assert!(error.previous().is_none());
    }

    #[test]
    fn missing_before_preserves_package_identity_message_and_code() {
        missing(
            TransactionStateService::new().before("u\0\n").unwrap_err(),
            "u\0\n",
        );
    }

    #[test]
    fn missing_after_preserves_package_identity_message_and_code() {
        missing(
            TransactionStateService::new()
                .after("nonexistent")
                .unwrap_err(),
            "nonexistent",
        );
    }

    // The Vec is PHP array-construction input, not a PHP duplicate-key map.
    #[test]
    fn field_construction_keeps_first_position_and_last_value() {
        let mut service = TransactionStateService::new();
        service.push(
            "n",
            WalletKey::Text("id".into()),
            fields(&[("balance", "0"), ("first", "1"), ("balance", "7")]),
            vec![],
        );
        assert_eq!(
            service.before("n").unwrap(),
            fields(&[("balance", "7"), ("first", "1")])
        );
    }

    #[test]
    fn numeric_string_uuids_remain_distinct_logical_keys() {
        let mut service = TransactionStateService::new();
        for uuid in ["0", "01", "-0", ""] {
            service.push(uuid, WalletKey::Integer(0), vec![], vec![]);
        }
        assert_eq!(
            service
                .snapshot()
                .into_iter()
                .map(|(k, _)| k)
                .collect::<Vec<_>>(),
            ["0", "01", "-0", ""]
        );
    }

    #[test]
    fn rollback_replaces_state_in_supplied_order() {
        let mut service = TransactionStateService::new();
        service.push("old", WalletKey::Integer(1), vec![], vec![]);
        service.rollback(vec![(
            "other".into(),
            StateEntry {
                wallet_id: WalletKey::Integer(i64::MAX),
                before: fields(&[("z", "1"), ("a", "2")]),
                after: vec![],
            },
        )]);
        assert!(!service.has("old"));
        assert!(service.has("other"));
        assert_eq!(
            service.snapshot(),
            vec![(
                "other".into(),
                StateEntry {
                    wallet_id: WalletKey::Integer(i64::MAX),
                    before: fields(&[("z", "1"), ("a", "2")]),
                    after: vec![]
                }
            )]
        );
    }
    #[test]
    fn snapshot_construction_keeps_first_position_and_last_value() {
        let mut service = TransactionStateService::new();
        service.rollback(vec![
            (
                "first".into(),
                StateEntry {
                    wallet_id: WalletKey::Integer(1),
                    before: vec![],
                    after: vec![],
                },
            ),
            (
                "second".into(),
                StateEntry {
                    wallet_id: WalletKey::Text("1".into()),
                    before: vec![],
                    after: vec![],
                },
            ),
            (
                "first".into(),
                StateEntry {
                    wallet_id: WalletKey::Integer(2),
                    before: fields(&[("changed", "5")]),
                    after: fields(&[("changed", "15")]),
                },
            ),
        ]);
        assert_eq!(
            service.snapshot(),
            vec![
                (
                    "first".into(),
                    StateEntry {
                        wallet_id: WalletKey::Integer(2),
                        before: fields(&[("changed", "5")]),
                        after: fields(&[("changed", "15")])
                    }
                ),
                (
                    "second".into(),
                    StateEntry {
                        wallet_id: WalletKey::Text("1".into()),
                        before: vec![],
                        after: vec![]
                    }
                ),
            ]
        );
    }
}
