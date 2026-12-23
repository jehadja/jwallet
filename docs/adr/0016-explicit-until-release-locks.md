# ADR-0016: Explicit backend leases for zero lock duration

Status: accepted source/API mapping after independent source and 54-control review.

The pinned wallet permits lock duration zero. The actual locked reference probe
`docs/analysis/native-lock-events-reference/review.json` observed no-expiry array
and Redis locks, a 86400-second database lock, no reentrancy marker, exclusion
while held, and reacquisition after the outside-transaction callback releases.
The stock SDK deliberately rejects zero in its finite lease API.

Add an explicit native `Repository::lock_until_release` capability backed by the
existing Lock callback, owner-token release and cancellation machinery. Existing
`lock(name, Duration::ZERO)` continues to reject zero; positive leases are unchanged.
The exact reviewed cache/facade source policy now contains eight additive file
paths. Database SDK transaction support remains independently pinned and unchanged.

Memory stores an owner with no expiry, Redis executes SETNX without expiry, the
database driver acquires its real 86400-second default lease, and discard keeps
its explicit no-lock behavior. Typed stores, Arc, erasure, lazy resolution and
the selected first failover lock store forward the capability. A finite-only
custom store returns an honest capability error. No Duration::MAX substitute or
process-local mutex stands in for backend exclusion.

Jwallet maps configured zero to this explicit operation. Its reentrancy marker
reports false at zero, matching the reference's absent marker. Native owner
retention is independent of that marker, allowing explicit release and wallet
transaction-boundary cleanup to release the actual owned lease safely. The PHP
source's marker-gated manual releases skip zero leases; native owner cleanup is
a deliberate safety mapping, not a claim of equality for that unexecuted source
outer-transaction edge. Wrong-owner and stale-owner release cannot remove a
successor. The actual reference outside-transaction results remain separately
scoped from native transaction and cancellation controls.

The isolated candidate passed 13 new controls and 41 retained cache controls after
five actual wrong-expiry/capability failures. New controls cover memory clock
travel, real database expiration, real Redis GET/PTTL, selected custom errors,
legacy API behavior, owner exclusion and callback/cancellation cleanup. Root
consumer red/green, backend and release checks remain distinct gates. Native
financial event rollback follows ADR-0015 and preserves its documented source
difference.
