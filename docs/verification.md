# Jwallet 0.0.1 verification

This testing version is intended for disposable data. A green Rust suite alone
cannot establish that the PHP and Rust implementations behave identically.

## Reproduce the local checks

Use Rust 1.99 or later, Python 3.11 or later, and an installed Redis server
for the Redis controls. Set `JWALLET_REDIS_SERVER` to its executable if
`redis-server` is outside your PATH.

```sh
python3 tools/package-sdk.py --check
cargo test --locked --all-features
cargo test --locked --manifest-path website/Cargo.toml
```

The initial source export passed 2,117 tests with all features and the SDK
distribution check. The separate Laravel Rust application exercises the HTTP
examples in SQLite. See the [fixture notes](../tools/fixture-tape/portable/README.md)
for the stored reference material. Running the local suite does not repeat the
full live database matrix or the PHP capture.

## Recorded results from December 23, 2026

All 288 primary scenarios passed in the Rust runs for SQLite, PostgreSQL,
MySQL and MariaDB. The separate SQLite comparison with
[the PHP reference](https://github.com/bavix/laravel-wallet/tree/8d1b74ba3d24e98821fe4391633b7d910a91159a)
matched 285 of 288 observations.

| Reference test | Observed difference |
| --- | --- |
| `WalletFloatTest::test_ether` | Rust retained the exact large amount. |
| `WalletFloatTest::test_bitcoin` | Rust retained the exact large amount. |
| `SoftDeletesTest::test_default_wallet_soft_delete` | Depositing 1, soft deleting the wallet and depositing 2 yielded a reported balance of 3 in both systems. PHP persisted 1. Rust persisted 3. |

The [execution summary](development/verification-dec23/summary.json) records
the earlier run counts and artifact identifiers. The raw local execution
logs and disposable databases are excluded from this repository.

## Before handling real funds

Reconcile the differences above. Exercise cancellation, lock expiry and
concurrent workers with the actual database and cache configuration.
Test duplicate requests and uncertain commit outcomes. Review the
[commit policy](adr/0018-wallet-commit-integrity.md), the three
[SDK overrides](porting/sdk-compatibility-installation.md), and your
recovery procedures. A release audit and complete behavioral parity remain open.
