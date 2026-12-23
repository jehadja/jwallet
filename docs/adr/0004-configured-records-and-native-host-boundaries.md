# ADR-0004: Share real configured record state behind stable facades

Status: Accepted contract for test authoring; implementation and full adapter
verification remain pending. Date: 2026-12-05.

## Context

Source tests inspect the actual configured models returned by wallet operations
and transfer relationships. They call MyWallet.helloWorld, read a custom persisted
bank_method and a per-instance cached Money accessor, and check concrete wallet
and transaction types. Resolving an unrelated fixture object or returning a
class label would not preserve those expectations.

Laravel Rust 0.2.0 native Model is Sized with static META. We cannot invent a
dynamic native Model object or mutate its static table. The
[DEV proposal](../development/configured-record-factory-proposal.md), pinned
models/repositories/provider, and source extension tests establish the required
package adapter boundary.

## Decision

Keep the Arc wallet/transaction/transfer facades while exposing real concrete
record projections through `record<T>()`. Per-family object-safe Record and
RecordFactory traits construct the actual concrete record from shared Arc state.
The facade and its concrete record share the same underlying current/original
attributes, identity and persistence state. Refresh updates that state without
silently replacing the record allocation or its source per-instance accessor
caches. No factory receives an expected class label.

Ordered raw attributes distinguish missing fields from present null. Use an
explicit value carrier for null, boolean, signed PHP integer, legacy float,
text, decoded JSON metadata and zoned datetime. Preserve native database raw
types independently from casted model views and DTO types. Exact money remains
text/arbitrary-precision arithmetic; a legacy float variant is a boundary
observation, not an internal money representation.

An explicit RecordSeed may allocate/store input state and support raw transport
reads during this phase. It must not supply wallet defaults, balances, monetary
calculations or observer outcomes. Factories only create the selected concrete
projection. Transformers produce write attributes; repositories perform actual
SQL; model operations preserve casts/mutations/events. These remain distinct
extension points.

Keep two source selection routes distinct:

1. Base-model container factories supply repository model prototypes. The Money
   test replaces the base Transaction binding before repository resolution.
   Existing singleton repositories may retain their previously resolved model.
2. Configured relation factories supply classes selected by the model config.
   The MyWallet test changes wallet.model at runtime before resolving the
   holder's default relation. It does not retroactively change existing records.
   Changing the base Transaction binding does not itself rewrite the configured
   transaction relation class.

The host initially binds both routes to its actual TestWallet, TestTransaction
and TestTransfer factories. A per-application configured-factory store and typed
configuration setters represent relation selection; normal container trait
bindings represent prototype selection. Their implementation must preserve
resolution/caching timing, rather than always consulting one global factory.

Preserve lazy table resolution. The source getTable memoizes config on its first
read, so an unsaved seed can carry no resolved table. Its table is the logical
model name: the source host returns `wallet` from getTable while the connection
prefix makes the physical SQL table `testswallet`. Retain that distinction on
hydration. Native database config/source does not expose an equivalent verified
table-prefix facility; the package SQL adapter must apply per-connection naming
consistently to migrations, repositories, relations and raw queries. Dynamic
repositories use the documented native `db::table` path with properly bound
values and quoted identifiers. A logical label without a corresponding actual
physical-table query is invalid.

## Native fixture boundaries

Real persisted host records use native framework models/queries. A source
unsaved Item has no key; native ModelKey does not support Option keys or an
invented unsaved constructor. Its concrete host adapter therefore retains
`record: None`, an unsaved HolderRef and absent source attributes. Persistence
later supplies an actual native record and key. It cannot manufacture key zero
or insert a row merely to satisfy the type system.

Polymorphic payable hydration uses the public host resolver capability. Known
canonical kinds dispatch to real native reads and return their actual concrete
host models; a lookup label alone is not an instance assertion. QA's native
UserConfirm resolver probe verifies this limited boundary.

Source zero-depth checkpoints use an actual default-connection query's native
QueryInfo.joined_transaction observation. QA verified outside/inside/after
native transaction behavior. This is a zero predicate, not an exact positive
depth API or a settled production nested-transaction policy.

## Consequences and remaining gates

QA must prove actual factory bindings, concrete type projections, shared-state
identity and configured-table insert/query/reload, including a custom column.
Primary tests still call package operations and inspect their returned records.
The final fixture review remains pending until all suite support stabilizes.
No factory/persistence semantics, wallet behavior, backend parity or meaningful
behavioral-red evidence is established merely by accepting this contract.

The complete authored and independently BA/QA-reviewed 288-case suite remains
the gate before wallet implementation. All additional native adapter probes
are separately accounted infrastructure evidence.

## Generated host-fixture datetime encoding

Locked PHP fixtures store generated `created_at`/`updated_at` as raw SQLite TEXT
in `Y-m-d H:i:s`. The selected native temporal codec stores SQLite Timestamp
with `T` and `+00:00`. The actual producer profile verifies PHP/app zones are UTC.
For these captured host-fixture fields only, the native consumer may compare
the same UTC instant at exact source second precision while retaining both raw
strings and requiring actual DB TEXT types. All other fields remain exact,
including nulls, integers, JSON TEXT and field presence.

This is an explicit generated-time representation mapping, not raw-spelling
equality. Prove it with real inserted/query rows and controls rejecting changed
instants, extra fractional precision, missing fields and different raw SQL types.
Hydrated struct equality alone is insufficient. It does not establish SQL string
ordering equivalence, nor authorize normalization of explicit ClockFake offsets,
formatted error messages, or package ledger dates without separate source proof.

The separate [actual clock/persistence probe](../architecture/probes/clock-persistence/observations.json)
now demonstrates why that boundary matters. With fake clock
`2010-01-28T15:00:00+02:00`, wallet/transaction-created event payloads retain
epoch 1264683600 and the original offset. Returned and freshly read transaction
dates store raw TEXT `2010-01-28 15:00:00` and cast as UTC15:00, epoch1264690800:
an actual 7,200-second difference. Wallet row timestamps instead use system
time. Preserve these distinct source paths; normalizing both transaction/event
values to the fake clock's instant would erase observable behavior. The extra
PHP-only probe passes nine checks with unchanged source/lock and contributes no
original-case coverage or Rust matches. Explicit epoch mass-assignment inputs
remain a different source path and require their own mapping.
