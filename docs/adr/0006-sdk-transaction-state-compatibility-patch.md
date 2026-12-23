# ADR-0006: Expose the selected SDK connection's transaction state

Status: accepted by the user; local adoption follows the active stock-SDK
31-case capture and joint seal. This decision does not itself change Cargo or
claim that wallet transaction behavior is implemented.

## Context

Pinned PHP DatabaseService executes its callback directly when the selected
connection already has a transaction. The installed Laravel Rust 0.2.0 API
creates a nested savepoint when transaction is called inside a native outer
transaction. A package-local nesting flag misses native caller transactions.
The SDK's correct task/connection-specific predicate exists but is private.

The [public-API boundary review](../analysis/framework-transaction-boundary-review.md)
found no supported pure equivalent. The query-listener SELECT probe is valid
test instrumentation, but performing a query to infer transaction state would
add production effects. Global callback state does not identify the selected
connection. Private Debug parsing or unsafe access is unsuitable.

## Decision

Adopt exactly the [tested visibility patch](../../tools/framework-probes/transaction-state/transaction-state-public-api.patch)
to laravel-rust-database 0.2.0: make AnyConnection.in_transaction public, with its
existing implementation body unchanged. Preserve the upstream crate version,
all other files and MIT license. Keep the selected facade laravel-rust at 0.2.0.

After the stock capture is sealed, vendor the verified upstream archive at
`vendor/laravel-rust-database-0.2.0`, retain the original `.crate` archive and a
complete original/patched file manifest, and select the vendored crate through
the root Cargo patch table. The approved upstream archive checksum is
`891d1f329ffaf0adcb9a1a97ec791eb5c4ecdb59a802e1964e52871c26568f37`.
Only src/db/neutral.rs may differ, with exactly the reviewed visibility change.

QA must extend executable-source provenance for this one approved override:
verify the original archive checksum and contents, the complete selected
vendored tree and exact patch, and bind both policy and source artifacts into
retained/current capture barriers. Continue rejecting other unreviewed
path/git/patch dependencies. Mutation, missing-file, extra-file and wrong-selected
dependency controls must fail closed. Review the actual adoption independently.

## Alternatives and consequences

Keeping the stock SDK preserves simpler installation but leaves exact nested
transaction integration unresolved. A cooperative host transaction flag also
leaves ordinary native SDK callers uncovered. An SDK upgrade could replace this
patch only after a selected version's public API and executable semantics are
verified; no speculative upgrade is part of this decision.

Cargo patches are selected by the consuming application's workspace root; a
library's patch declaration does not propagate automatically. Installation must
explicitly show the application's override using the same reviewed vendored
crate. Keep publish=false while packaging/distribution and the broader release
gates remain unfinished. Do not describe an unpatched stock installation as
having this capability.

The [isolated probe](../../tools/framework-probes/transaction-state/evidence.json)
and [independent review](../analysis/transaction-sdk-compatibility-probe-review.md)
retain four passing SQLite tests for current task/connection selection, detached
handles, native outer joining, rollback cleanup and spawned-task separation.
The probe omits source false/empty callback policy, exception wrapping and package
event hooks. Those remain separate TDD implementation and differential gates.
PostgreSQL/MySQL/MariaDB, cancellation and full provider lifecycle are also open.

SDK adoption changes executed dependency sources. Re-run the affected Rust
quality/MSRV checks and establish fresh paired evidence before any current-head
parity claim. Preserve the stock 31-case snapshots as immutable historical proof.

Related: [ADR-0001](0001-framework-evidence-and-compatibility-boundaries.md),
[default-wallet contract](../architecture/default-wallet-contracts.md).
