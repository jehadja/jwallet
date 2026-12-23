# ADR-0014: Native cache lifetimes and result capabilities

Status: accepted after independent source/provenance and runtime reviews.

The pinned cache SDK accepts finite lifetimes and exposes void write/flush
success. Jwallet's storage contract also needs nullable TTL, actual configured
boolean results, and source database/discard deletion semantics. Encoding
permanent storage as a large finite duration or discarding a custom false would
change wallet behavior.

Select the exact reviewed Laravel Rust cache and facade 0.2.0 source trees,
alongside the existing database compatibility source. The facade contains its
private database cache driver, so a cache-crate override alone is insufficient.
The complete selected sources, original archives, MIT licenses, seven additive
file deltas, and four independent review bindings are recorded in
`docs/architecture/cache-framework-patches.json`. Registry sources remain intact.

Add native `forever`, `forever_many`, `delete`, `put_with_result`,
`put_many_with_result` and `clear_with_result` capabilities through typed stores,
erasure, lazy resolution, failover and repositories. Preserve existing finite
write, forget, flush and lock methods. Old custom stores retain their existing
finite/bulk operations; custom boolean capabilities override the new methods.
False is a normal result; failover retries actual errors only.

Memory and Redis retain permanent values. Database permanent storage uses the
reference's exact 315360000-second lifetime. Database deletion succeeds after
actual SQL even when the key was absent; legacy SDK forget retains its had-value
result. Native discard maps the reference null store: writes return false,
delete/clear true, empty forever batches true, and empty finite batches false.
Built-in memory, Redis and database finite empty batches return false; custom
batch results remain authoritative.

Jwallet storage configuration uses `Option<Duration>`: `None` selects permanent
storage, `Some(Duration::ZERO)` deletes, and positive durations expire. A signed
configuration adapter maps nonpositive source seconds to zero; no PHP runtime
or signed-duration parser is introduced. Wallet lock leases remain finite.
All wallet inputs are rounded before any batch write or deletion.

The isolated candidate passed 41 actual controls after recorded behavioral reds,
including owned Redis, SQLite, custom errors/false results, memo invalidation,
empty batches, prefixes and legacy compatibility. Actual root consumer execution,
other SQL backends, quality/MSRV and packaged application verification are
separate gates; source adoption does not certify full wallet parity.

Application workspace roots must select all three overrides. Package distribution
includes the reviewed source bundles and original archives. See
`docs/porting/sdk-compatibility-installation.md` for consumer installation.
