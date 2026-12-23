# Installing the development SDK compatibility sources

Jwallet targets Laravel Rust 0.2.0 with Rust 1.99. The development workspace
selects three reviewed source overrides, retaining the original archives and MIT
licenses. No registry source is edited and no framework version is upgraded.

| Crate | Required capability | Source review |
| --- | --- | --- |
| `laravel-rust-database` | Native transaction state, precommit callbacks and acknowledged commit identity | [ADR-0011](../adr/0011-native-precommit-and-commit-outcome.md), [exact source manifest](../architecture/framework-patches.json) |
| `laravel-rust-cache` | Permanent values, actual write/delete/clear results and explicit until-release locks through configured stores | [ADR-0014](../adr/0014-native-cache-lifetimes-and-results.md), [exact source manifests](../architecture/cache-framework-patches.json) |
| `laravel-rust` | Its private database cache adapter's permanent lifetime and deletion result | Same ADR-0014 and cache manifest |

The database source has 64 files derived from its original 63-file archive.
Facade and cache sources retain their complete 379- and 18-file trees; only eight
files across those two crates have reviewed additive changes. Existing finite
cache/forget/flush/lock methods retain their source bodies. The new result APIs
preserve configured false values and native errors. Historical visibility-only
acceptance remains separate from the later transaction and cache reviews.

## Application workspace root

Cargo reads patch declarations from the consuming application's workspace root.
A dependency's own patch table does not propagate to its consumers. An application
adjacent to this checkout must select all three sources:

```toml
[dependencies]
jwallet = { path = "../jwallet" }
laravel-rust = { version = "=0.2.0", default-features = false, features = ["database-sqlite"] }

[patch.crates-io]
laravel-rust-database = { path = "../jwallet/vendor/laravel-rust-database-0.2.0" }
laravel-rust-cache = { path = "../jwallet/vendor/laravel-rust-cache-0.2.0" }
laravel-rust = { path = "../jwallet/vendor/laravel-rust-0.2.0" }
```

Select at least one SQL backend: `sqlite` (default), `postgres`, or `mysql`
(the latter covers MySQL and MariaDB). The SDK does not support a driverless
database build; `redis` adds cache support and does not select a SQL driver.
Adjust paths and database features for the application. Put this patch table in
the workspace root even when the application is a member crate. Commit the
resolved application Cargo.lock and inspect each selected source:

```sh
cargo tree --locked -p laravel-rust-database
cargo tree --locked -p laravel-rust-cache
cargo tree --locked -p laravel-rust
```

Keep the reviewed vendor crates outside application formatting/workspace members.
Reformatting their source changes the complete source manifests. Custom finite-only
cache stores continue to implement the legacy APIs; permanent writes require a
native `forever` capability. Boolean-capable custom stores override the new result
methods. Positive wallet lock leases use the unchanged finite API. Zero-duration
leases use the explicit `lock_until_release` capability: memory and Redis retain
actual owner tokens without expiry, while the database store keeps its native
one-day lease. See [ADR-0016](../adr/0016-explicit-until-release-locks.md) for the
source-backed cleanup safety mapping and limitations.

## Extracting sources from the development package

Cargo omits nested Cargo packages from an outer crate. Jwallet's development
package therefore contains exact reviewed SDK source bundles, original `.crate`
archives and patch artifacts under `vendor/archives/`. The
[distribution manifest](../architecture/sdk-distribution.json) records every source
member and archive hash.

From the extracted Jwallet directory, verify the bundles before extraction:

```sh
python3 - <<'PYSDK'
import hashlib, json, pathlib
manifest = json.loads(pathlib.Path("docs/architecture/sdk-distribution.json").read_text())
archives = [manifest["source_archive"], *manifest["additional_source_archives"].values()]
for archive in archives:
    actual = hashlib.sha256(pathlib.Path(archive["path"]).read_bytes()).hexdigest()
    assert actual == archive["sha256"], archive["path"]
PYSDK
mkdir -p vendor
tar -xzf vendor/archives/laravel-rust-database-0.2.0-jwallet-compat.tar.gz -C vendor
tar -xzf vendor/archives/laravel-rust-cache-0.2.0-jwallet-compat.tar.gz -C vendor
tar -xzf vendor/archives/laravel-rust-0.2.0-jwallet-compat.tar.gz -C vendor
```

This restores the three directories used by the application patch table. Extraction
never edits application Cargo configuration. The original archives, MIT notices
and patch artifacts remain available alongside the bundles. From the source
checkout, `python3 tools/package-sdk.py --check` verifies the reproducible bundles
against the exact independently reviewed source policies.

## Verification scope

The native transaction candidate passed thirteen SQLite capability controls.
The combined cache and until-release candidate passed 54 actual controls across memory, custom stores,
SQLite and owned Redis, after recorded behavioral failures. Those candidate
results are not root-library execution or full backend certification.

Root tests, differential observations, SQL/cache/lock matrix, MSRV, feature,
rustdoc and packaged-consumer checks are tracked separately in
[verification notes](../verification.md). The earlier source/package
snapshots remain historical. The crate remains unpublished on crates.io while these gates and
recorded behavior differences are open.
