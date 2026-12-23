# ADR-0011: Native precommit hooks and acknowledged SQL commit outcome

## Status

Accepted for local development on 2026-12-08 after independent BA and QA
source/provenance review and twelve passing isolated SQLite controls. Root
integration and the backend/release gates require fresh execution. This extends
the capability selected in ADR-0006; it does not relabel historical snapshots.

## Context

Pinned PHP RegulatorService commits aggregated balances through its configurable
projector/repository before the outer SQL commit. SDK 0.2.0 exposes only
post-commit callbacks. Jwallet-owned callback coordination passes its controls,
but two runnable native SDK transaction controls observe premature balance SQL
(10 and 17 instead of 0), and no native projector invocation. Post-commit balance
writes would lose SQL atomicity. Inferring transaction state from queries or
cooperative application flags does not cover ordinary native callers.

The SDK also dispatches child after-commit callbacks before parent callbacks.
A package callback flag cannot safely identify an acknowledged SQL commit when
an earlier child listener throws. Cancellation after the native commit handoff
must not restore previously committed cached balances.

## Decision

Select the exact database-only compatibility patch retained in
`tools/framework-probes/precommit/database-precommit-compatibility.patch`.
Keep the facade/database versions at 0.2.0, the original archive and MIT notice.
No registry sources or core framework crate are changed. The complete current
64-file manifest and original 63-file manifest live in
`docs/architecture/framework-patches.json`; the former visibility-only policy
is retained separately.

`AnyConnection::before_commit_once` enlists work against that connection's joined
frame. Unique tokens remove registrations on child rollback without removing
later registrations under the same key. Released children wait for the root.
Root hooks run in the actual caller/root transaction scope, outside physical
connection locks, before the SDK hands off its cancellation-safe SQL commit.
Hook registration during flush is rejected. Native rollback error policy is
unchanged.

`AnyConnection::transaction_scope` returns a process-local root identity and a
shared acknowledged-commit token. Savepoints share it; other tasks and detached
handles do not join it. Root SQL commit sets the flag before any after-commit
callbacks. The flag remains false for pending or aborted transactions; it is
not a nesting depth, durable ID, or proof of rollback completion.

Jwallet uses native root identity for pending balances and event isolation, and
the outcome token for cache restoration. Domain amounts remain exact Rust values;
this patch adds no PHP numeric coercion or business behavior to the framework.

## Evidence and consequences

The [BA review](../analysis/sdk-native-precommit-review.json) and
[QA review](../qa/sdk-precommit-twelve-review.json) verify the exact source and
independent twelve-control execution. Tests cover SQL timing, key deduplication,
savepoint rollback/reuse, root rollback, hook error identity, named connections,
manual scoped transactions, cancellation before/after handoff, scope identity,
and native outcome preceding child listener failure. The external SQL ROLLBACK
control does not induce a secondary rollback failure; that path is not claimed.

Consuming application roots still need the Cargo override described in the
[installation guide](../porting/sdk-compatibility-installation.md). This is a
local compatibility dependency, not a released stock framework API. No full
wallet/backend/cache/lock parity or release readiness follows from these probes.

## Connection-bound callback supplement, 2026-12-08

The financial A/B integration baseline retained A's actual SQL ledger row but
lost its pending balance (0 instead of10) when innermost B rolled back. Global
`db::after_commit` attaches work to the innermost frame, which can be another
connection. Select the exact combined connection-callback patch named in the
current manifest, after independent [BA](../analysis/sdk-connection-callback-review.json)
and [QA](../qa/sdk-connection-callback-review.json) review and13 passing isolated
controls. Only connection.rs and neutral.rs extend the earlier64-file candidate.

`Connection::after_commit` / `AnyConnection::after_commit` choose that handle's
joined frame and delegate the existing callback registration/context policy.
Jwallet routes pending/event/lease cleanup to the actual financial connection.
The new control proves A's callback survives B rollback, A's own rolled-back child
callback is discarded, and outside-A callbacks run immediately. The earlier
12-control source/manifest and acceptance remain historical. Actual wallet
integration and all backend gates still require fresh execution.
