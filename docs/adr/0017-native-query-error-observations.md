# ADR-0017: Typed native query errors with retained diagnostics

Status: accepted finite API/observation mapping after BA and QA characterization;
combined execution acceptance remains a separate gate.

## Context

The user requires functional and structural parity through idiomatic Rust, rather
than recreating PHP runtime representations. Pinned
`MultiWalletTest::test_wallet_unique` expects the base `QueryException` category.
Actual Laravel/PDO throws `UniqueConstraintViolationException`, SQLSTATE `23000`,
with a real PDO cause and SQLite primary error `19`. Actual Rust retains
`ErrorKind::Query`, SQLx `UniqueViolation` extended error `2067`, and typed native
query details. Both leave one original wallet and no second insert or ledger rows.

Their raw messages, cause representations, connection labels and SQL differ:
Laravel renders nine bindings; the native builder binds eleven values, including
explicit nullable fields. Native binding values are hidden unless the SDK marks
them visible. Jwallet must not fabricate PDO messages, codes, causes or bindings.

Characterization and independent review:
[actual evidence](../qa/query-native-boundary-characterization/characterization.json),
[BA review](../analysis/query-native-boundary-source-review.json).

## Decision

Keep the library's native errors and typed SQLx/query accessors. The observer maps
an actual typed unique violation to the corresponding source subclass; a bare
`Query` enum without the actual database/query witnesses does not establish it.

Allow a separate **native framework boundary equivalence** for this characterized
SQLite case. Validate the actual error against its diagnostic, real source
subclass/PDO cause/SQLSTATE, native SQLx unique kind/extended code, actual INSERT
and table, exact violated column list and primary SQLite code. Interpret these
facts independently on both sides. Compare every other assertion, error,
checkpoint, ordered event and actual database effect with the ordinary rules.

Retain the original raw errors and diagnostic sidecars, with their hashes and
explicitly unequal codes/messages/causes/SQL. Report this interpretation separately
from literal diagnostic equality. It is not a generic query tolerance or permission
to omit an error, change rows, accept a foreign constraint, or normalize money.
Other cases/drivers require their own evidence before extending the mapping.

The finite interpreter is [native_query_boundary.py](../../tools/parity/native_query_boundary.py).
Its controls reject unsupported cases/drivers, missing causes, wrong SQLSTATE,
non-unique native failures, inconsistent error witnesses, altered columns, wrong
operations/binding arity, duplicate columns and changed native carrier structure.

## Consequences

Consumers retain useful native diagnostics and typed causes. Original PHPUnit and
Rust assertions remain independent. Full error-string equality is not claimed
for this boundary; one explicit equivalence disposition accompanies the retained
raw difference. No production arithmetic or persistence behavior changes for this
observation mapping. Integration and actual paired execution must still pass.
