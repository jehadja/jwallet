# ADR-0009: Compare SQL monetary values across native driver representations

Status: Accepted for differential observation of SQL monetary columns under the
user's functional, idiomatic Rust port direction. Backend execution and broader
compatibility remain separate gates.

## Evidence and intent

The actual deposit pilot in `docs/qa/wallet-financial-deposit-derived-pilot/`
records PHP SQLite `wallets.balance` as integer zero and Rust's exact TEXT column
as the string `"0"`. These are driver representations of the same booked value.
The Rust port intentionally retains exact decimal strings instead of reproducing
SQLite floating-point affinity. Original business/API assertions still execute
independently in both languages.

ADR-0008 governs production canonicalization of `transactions.amount` only.
It does not authorize changing stored fees, discounts, formatted values or
metadata. This decision adds a distinct, observation-only SQL mapping.

## Decision

For comparison of actual SQL projections, map only these monetary columns to an
explicit exact monetary-value representation:

- `wallets.balance`
- `transactions.amount`
- `transfers.discount` and `transfers.fee`

Canonicalization may remove redundant signs/leading zeros/fractional zeros and
negative zero. It must preserve every nonzero decimal digit and magnitude and
must never round, truncate, use a binary float as the canonical accumulator, or
silently limit precision. It cannot make unequal values compare equal. A raw
floating-point driver result outside the characterized safe transport mapping
fails closed; it is not evidence for arbitrary-precision equivalence.

Retain the original typed SQL values in each raw observation artifact. Report
this mapping explicitly in comparison results. Keep source assertions and actual
API/checkpoint observations unchanged: a formatted amount, event balance, error,
metadata value or explicitly tested scalar type is not a SQL money projection.
All other SQL columns remain subject to their existing explicit identity/time,
JSON and scalar mappings. JSON decoding must preserve null versus empty and all
nested values; it does not authorize monetary normalization inside metadata.

## Limits

This mapping does not prove equality of physical SQL column definitions,
DECIMAL(64,0) limits, backend rounding or out-of-range errors. Those remain
backend-specific compatibility checks and gaps until actually verified. It
establishes no new matched case merely because the mapping exists. Both original
scenarios must pass and actual rows, ordering, links, events and checkpoints must
still compare successfully under the recorded profile.
