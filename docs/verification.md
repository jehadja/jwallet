# Jwallet 0.0.1 verification

This testing version is intended for disposable data. A green Rust suite alone
cannot establish that the PHP and Rust implementations behave identically.

## Open findings from the second review

Additional SQLite checks outside the passing suites reproduced incorrect
outcomes involving revoked credit, refunds after changes to a payment and
a failed transfer inside an application-owned transaction. A successful
replay can return a historical receipt after a ledger leg changes. Verify
the current ledger separately. Testing with disposable data only remains
essential. The results below describe what each suite actually exercised.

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

## Review fixes for the testing version

The [posting and settlement decisions](adr/0018-wallet-commit-integrity.md)
describe deliberate differences from the PHP implementation. The original
288 scenarios remain separate from the added regression cases.

The updated build passed 2,143 Rust tests with all features, five Redis
controls and 13 tests in the Laravel Rust example application. Four of the
app tests passed together in ten consecutive runs. The disposable PHP test
host passed all 288 cases with three PHPUnit notices about mocks. The new
SQLite observation run matched 285 of 288 cases against the pinned reference.
It reused the recorded PHP fixtures for the financial profiles. The three
differences are the same ones listed below. Passing the individual tests and
matching the full observations are separate checks.

| Risk | What the tests verify |
| --- | --- |
| Stale balances | [Separate Laravel application instances](../website/src/balance_checks.rs) share a file-backed SQLite ledger. After deposits of 100, 10 and 5, SQL and the ledger agree on 115. A later attempt to spend stale credit fails. |
| Cache eviction | Eviction immediately after the SQL update leaves 105 in the cache. A subsequent deposit of 1 leaves 106. |
| Stale instructions and fees | [Financial checks](../tests/php_parity/financial_hardening.rs) cover a changed pending debit, a second attempt with the same handle, fees, cumulative batch debits and fractional minor units. |
| Ambiguous commit | [Listener checks](../tests/php_parity/events_behavior_checks.rs) verify that an acknowledged failure remains visible. A retry using the same operation UUID retrieves the original transfer. |
| Concurrent retry | Two independent app instances submit one transfer of 30. After restart and reconciliation, the balances are 70 and 31, with exactly one transfer and four ledger entries including the two opening deposits. |
| Refund integrity | Two buyers request refunds of 80 against a merchant balance of 100. One refund settles. After restart the merchant has 20. A [refused status update](../tests/php_parity/transfer_repository_integration_checks.rs) also rolls back the movement if the application commits its outer transaction. |
| Batch size | [Batch tests](../tests/php_parity/batch_apply_policy_checks.rs) exercise 499, 500 and 600 transfers between two wallets and a duplicate in the last chunk. A rejected batch leaves no new rows or events. |
| Refund query count | [Purchase selection](../tests/php_parity/purchase_behavior_checks.rs) uses three ledger reads for either one or ten items sent to one receiver. This measures relation loading alone. |

The final server run passed 488 of 488 checks on each of PostgreSQL, MySQL
and MariaDB, including every primary scenario. The SQLite integration binary
passed 1,117 checks. Separate disposable server probes also exercised the two
simultaneous refunds and the concurrent request with a shared operation UUID.
Those probes used the build immediately before the UUID ordering correction.
The SQLite application checks ran again after the correction.

Existing databases need the [transfer history index migration](../database/migrations/2026_12_23_000001_index_transfer_history.rs).
Fresh schemas also constrain transaction and transfer states. For existing
schemas inspect old values and plan the equivalent constraints for your
engine before deploying. The index migration alone only adds the index.

The SQLite comparison checks event order as well as final balances. The
fixed-UUID transfer and exchange scenarios exposed an ordering regression
when rows were sorted by primary key. The lookup now orders by UUID and
preserves that order across query chunks.

## Earlier results from December 23, 2026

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
