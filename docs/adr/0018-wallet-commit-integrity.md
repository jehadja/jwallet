# ADR-0018. Keep wallet movements on one connection and identify committed failures

Decision for the December 23 implementation. Acceptance depends on the
[current verification](../development/verification-dec23/README.md).

## Durable balances

The pinned PHP soft-delete case deposits 1, soft-deletes the default wallet,
then deposits 2. The source assertion and final balance event both say 3.
The SQLite wallet row remains at 1 because an active-only update misses the
deleted row. See the [paired investigation](../analysis/named-relation/paired-triage.md).
A restart or cache miss could make two units disappear. Rust preserves 3 in
the row and keeps the deletion marker. This is an intentional difference in
observed SQL state. Keep it visible in comparisons alongside the two SQLite
precision differences. Never round the exact Rust amounts to match them.

Enlisted balance updates match the wallet table, connection, ID, UUID and
deletion state. Ordinary repository updates still target active rows only.
The number of updated rows must match the number of nonzero projections
before cache publication. A custom repository is responsible for writing the
actual participants on the selected connection and reporting the true count.
Jwallet cannot undo arbitrary external effects performed by extension code.

An atomic operation rejects a wallet routed away from its selected connection.
The built-in transaction and transfer writers check the final model route
inside the selected transaction. The purchase projection uses the same
financial connection for reads and writes. This is a single database boundary.
A custom service that writes through another pool must provide its own
coordination.

A hard delete can cascade to ledger entries. The pinned SQLite test host
disables foreign keys, while the server engines enforce them. Saving the same
model again retains the original key, UUID, holder and creation time. A key
collision fails the insert. Only surviving confirmed transactions back the
reopened balance. A new wallet object still gets a new identity. Force deletion
can destroy ledger history, so applications should restrict this operation.

## Commit outcomes

A child savepoint rollback discards only the child's queued events and pending
balances. Successful native cleanup uses the regulator that owns the pending
work. The selected dispatcher still receives cleanup if scratch cleanup fails.

A returned error can follow a successful commit. When
`Error::sql_commit_acknowledged()` is true, the SDK acknowledged SQL commit
before the error surfaced. For example, a listener or state cleanup can fail
after the ledger was written. Preserve the error for diagnosis and reconcile
the operation against the durable ledger. A false value gives no assurance of
rollback. In particular, nested operations depend on the outer transaction,
and cancellation or a transport failure can leave the caller uncertain.
Never retry a money movement solely because the call returned an error.
Applications need durable operation identities and duplicate protection.

## Cache eviction and lock order

Two instances can represent the same wallet at different times. A cache miss
after deposits of 37 and 5 used the older object's 37. Depositing 3 through
that object left SQL at 40 despite 45 confirmed in the ledger. The [regression
test](../../tests/php_parity/bookkeeper_checks.rs) requires 45 from SQL, the
ledger and the public balance. On a cold miss Jwallet takes the lock, checks
the cache again and reads the persisted balance for an existing record. An
unsaved wallet retains its original seed. If a transaction inserts a wallet
and then rolls back, its retained model also returns to the previous seed.

A [packaged consumer race](../development/verification-dec23/consumer-preflight.log)
reproduced a lock timeout. Two simultaneous transfers each took their own
sender's lock and then needed the other wallet. For an existing receiver
already available as a wallet or a loaded relation, Jwallet now takes both
locks in sorted UUID order before opening SQL. This preserves sender-first
validation, cast calls, lazy recipient creation and participant order for
state callbacks. The second lock does not add a participant to the state hook.

An unloaded receiver has no known UUID yet. Creating it for lock selection
would add observable writes on rejected transfers. Such calls and custom
casts that select a different wallet can still encounter contention. For a
known multi-wallet operation use the ordered `AtomicService::blocks` boundary
with all participants. The configured lease must cover the critical section.
A process pause, lease expiry or a cache outage requires separate operational
testing. These checks establish neither crash recovery nor distributed
exactly-once delivery.

## Safe operations and commit acknowledgement

The PHP safe methods catch package exceptions and return a fallback value.
Jwallet retains those fallbacks for ordinary package failures. When the SDK
has acknowledged a commit, safe transfer, exchange, gift, payment, refund and
confirmation methods propagate the error, including a package error from a
listener. Wrapping the error preserves acknowledgement through its previous
cause. This deliberate safety difference lets the caller distinguish a
committed failure from a declined operation. A fallback value still cannot
prove rollback. The host must reconcile ambiguous requests by durable
operation identity before retrying.

## Store isolation

The default balance and lock stores are process-local memory. The balance
lifetime is one day and the default lock lease is one second. A multi-worker
host must explicitly configure both `WalletStorageConfig` and
`WalletLockConfig` with stores shared by its workers. Enabling the Redis
feature alone leaves the defaults in place. Keep the balance store separate
from locks, other applications and unrelated cache data. For Redis, use a
dedicated logical database or separate instance. Prefixes do not constrain
the store-wide flush.

For scoped eviction call `StorageService::forget` with a wallet UUID.
`StorageService::flush` retains the PHP behavior of clearing the entire
configured store. Limit this operation to maintenance on an isolated store.
The host must authorize the caller and derive the wallet and any privileged
force operations from its own policy.

## Retained records and ledger states

Refreshing a persisted transaction requires the original key and UUID to
identify the same live row. Saves and deletes also check row identity.
A cold balance lookup uses the writer and checks the wallet UUID before
populating the cache. A transfer deletion verifies its original UUID,
endpoints and both ledger links before resetting either leg. The soft delete
runs after those resets within the same database transaction. This extends
the PHP observer transaction to include the deletion write.

New tables restrict transaction types and transfer states to the upstream
migration values. Older schemas still need a deployment-specific migration.
When hydrating a legacy SQL row Jwallet rejects unknown transaction types
and transfer states before exposing the model.

## Posting and settlement after the specialist review

A stored balance is the starting amount for ordinary posting. The writer
connection reads the original wallet identity and holder. Inside a transaction
the read requests a row lock. The default balance update checks the previous
value along with identity, holder and deletion state. A mismatch aborts the
transaction. SQLite can reject a stale snapshot on write. Surface that
failure to the application. Never repeat an ambiguous movement automatically.

Publish the calculated total once, even if an entry disappears after the SQL
update. Preserve the state-hit order for balance events. Direct Bookkeeper
reads remain cache operations. A manual Bookkeeper increase or a custom
balance projector can deliberately supply a different local value. It is
trusted only for the matching stored and cached pair on that model. These
extension hooks require trusted application code. Custom balance repositories
should implement `update_checked` with the same preconditions as the built-in
writer. This change adds a database read to balance-sensitive operations.

Refunds lock the selected wallets in ID order and verify the original live
purchase rows, status, UUIDs and linked legs before settlement. A caller-owned
transaction gets a savepoint. If the transfer repository reports fewer status
writes than expected, the method rolls back that refund and returns false.
The caller may still commit unrelated work in the outer transaction.

## Deliberate changes at the financial boundary

* Minor units must be integral by default, including inputs to forced or
  pending operations. The decimal APIs perform their scale conversion first.
  A custom `ConsistencyPolicy` can explicitly enable the source's fractional
  minor-unit handling for compatibility experiments. Mixed scales can then
  produce unequal legs. Keep this option disabled for ordinary posting.
* Ordinary and safe transfers and exchanges check the prepared debit including
  any fee paid by the sender. Explicit force retains overdraft behavior.
  Independent pending legs remain possible and do not reserve money.
* An ordinary confirmation compares the submitted owner, kind and amount to
  the stored instruction. An edit requires a fresh review. A rejected attempt
  leaves the stale handle unchanged. Explicit force uses the refreshed
  instruction. The write checks the identity, instruction and previous state.
* `TransactionQueryHandler::apply` checks cumulative debits in order.
  `TransferQueryHandler::apply_checked` checks combined prepared debits.
  The low-level `TransferQueryHandler::apply` retains the overdraft allowed
  by the pinned PHP transfer handler test. Both handlers expose
  `force_apply` for trusted callers.

## Recovering an ordinary transfer

`WalletService::transfer_once` accepts a durable, application-assigned UUID,
two persisted wallets, exact minor units and optional metadata. It owns the
outer transaction. The unique transfer UUID and the request stored in the
transfer's extra data are committed with both ledger legs. A matching request
returns that transfer even when the sender no longer has enough to repeat
the debit. A different request or a soft-deleted transfer yields
`ErrorKind::OperationConflict`. Concurrent attempts can also report a
database conflict. Reconcile with the same UUID after the first transaction
finishes. The method does not redeliver failed listener work.

The host must authorize each call, enforce unique request IDs, retain the
record and use the same amount text and metadata across attempts. Hard
deletion can remove the uniqueness record. Ordinary methods, purchases,
refunds and other operations still need application-level duplicate handling.
Identical metadata alone never establishes an operation's identity.

## Upgrading a disposable database

Run the registered transfer-history index migration for existing tables.
Fresh schemas constrain ledger states. Older installations should validate
existing rows before adding equivalent transaction and transfer constraints
for their engine. Reading invalid legacy states fails with a typed error.
