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
