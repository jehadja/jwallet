# ADR-0008: Canonical exact ledger amount strings

Status: Accepted for the transaction-amount persistence boundary under the user's explicit idiomatic Rust functional-port direction. Runtime verification and broader backend compatibility remain separate.

## Context

Transfer preparation computes amounts at configured wallet scales, so a value of thirty can reach persistence as `30.00`. Pinned PHP does not provide a stable, backend-independent lexical contract for the stored amount: the single-transaction path returns its saved model, while the multi-transaction path inserts and rereads models through SQL. SQLite NUMERIC affinity can change the scalar representation; reproducing that through floating point would endanger exact money.

Source entry points at pinned commit `8d1b74ba3d24e98821fe4391633b7d910a91159a`:

- [PrepareService.php](../../laravel-wallet/src/Services/PrepareService.php), `transferExtraLazy` at line106 and scale-selected subtraction at line119, derive the monetary legs.
- [AtmService.php](../../laravel-wallet/src/Services/AtmService.php), `makeTransactions` at line36, selects direct `insertOne` for one DTO and bulk insert followed by `findBy` for multiple DTOs.
- [TransactionRepository.php](../../laravel-wallet/src/Internal/Repository/TransactionRepository.php), `insert` at line24 and `insertOne` at line38, preserve this distinction; `findBy` rereads SQL rows.
- [Transaction.php](../../laravel-wallet/src/Models/Transaction.php), explicit amount integer/float getters at lines94/99 and casts at line129, separates amount conversion from formatting; there is no general amount decimal-format cast.

The original scenarios, actions, assertions and outcomes remain the acceptance contract. Rust ownership, types and internal representation may differ through explicit mappings. The strict supplemental [transfer pair assertion](../../tests/php_parity/transfer_core_checks.rs) compares `deposit.amount()` directly with the literal selected amount, such as `30`; it must remain a string assertion rather than parsing away unexpected differences.

## Decision

Canonicalize only the `amount` field entering `persistence::create_transaction`, using the existing exact decimal implementation's `exact_sum([amount])`. Use that same canonical string for the SQL value and returned RecordSeed. This creates one stable native ledger representation before and after reload.

Canonicalization preserves numeric value and every nonzero fractional digit. It removes redundant leading signs/zeros, redundant fractional zeros and negative zero: `30.00` becomes `30`, `-30.00` becomes `-30`, `1.2300` becomes `1.23`, `0.010` becomes `0.01`, and `-0.00` becomes `0`. It performs no rounding, integer truncation, float conversion, fixed-precision narrowing or magnitude cap. The actual arithmetic and its selected precision happen before this boundary.

Math and Formatter output scales retain [ADR-0003](0003-exact-numeric-compatibility-boundary.md). This decision does not normalize caller metadata, arbitrary record attributes, formatted balances, price inputs, transaction extra, or fee/discount fields. It does not authorize changing existing tests or treating an unequal business value as equal.

## Consequences and limits

The exact TEXT ledger can retain values beyond SQLite native integer or float precision. Stored and newly returned transaction amounts agree, while display APIs continue to control scale explicitly. The cost is an intentional native representation mapping rather than a claim to reproduce PHP's path-dependent scalar spelling.

Original physical `DECIMAL(64,0)` constraints, backend rounding/error behavior, and PHP scalar types inside SQL/model JSON arrays remain compatibility gaps. This choice neither removes those gaps nor establishes full cross-backend or PHP–Rust parity. No PHP float-affinity emulation, new probe, original assertion change or new matched-case credit follows from the ADR. Focused runtime checks must retain literal `30` expectations and verify that nonzero fractions and large exact values are not lost.
