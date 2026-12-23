# ADR-0012: Observe explicitly serialized model metadata by role

Status: Accepted for the single source-derived Product multi-wallet action below.
Implementation, negative controls and fresh execution are still required.

## Context

`ProductTest::test_product_multi_wallet` explicitly passes a preceding transfer's
loaded `toArray()` result as metadata to its onward transfer. The actual v2
capture has all four loaded relations and matching keys, business values, links,
checkpoints, errors and events. Its remaining 34 metadata leaves differ only in
fresh UUIDs, model timestamps, and integer versus exact-string ledger amounts.
See `docs/qa/wallet-financial-fifty-six-v2/product-raw-structural-diff.json` and
BA's independent source review. The original five assertions execute unchanged.

Comparing all metadata literally incorrectly treats this action's freshly
generated identities as business differences. Recursively rewriting arbitrary
metadata would conceal errors. Production money remains exact Rust strings.

## Decision

Add an observation-only mapping for this exact case and action. Select the two
onward transaction metadata cells through the actual onward transfer's deposit
and withdrawal links. Validate their identical model-derived objects and link
their transfer ID, UUID, status and all foreign keys to the actual preceding
transfer and actual related rows within each language's trace. Reject missing,
duplicate or ambiguous rows, mismatched links and unexpected model fields.

Only the preceding transfer and its `deposit`, `withdraw`, `from` and `to` model
roles may map their verified UUIDs to linked role identities and their valid UTC
six-digit model timestamps to explicit nondeterministic timestamp markers.
Require UUIDv7 and equality with each actual linked row's UUID. Require the same
observed metadata in both onward legs. Do not guess roles from array positions.

Only `deposit.amount` and `withdraw.amount` may use ADR-0009's exact monetary
value representation, after verifying equality to the actual linked ledger row
within that language. No float parsing, rounding, truncation or precision bound
is allowed. Preserve wallet balance strings, including the live pending balance
at serialization time; do not replace them with later SQL balance values.

Keep every other metadata field, arbitrary nested `meta` or `extra`, fee and
discount formatting, null-versus-missing distinction and scalar type unchanged.
Unknown cases and schemas receive no such mapping. Retain all raw observations
unchanged, declare this profile in comparison results, and bind this ADR plus
the mapper and controls as executable comparison inputs. After validating their
closed schemas, canonicalize field order only in these five model-role objects;
preserve insertion order inside arbitrary nested metadata and extra values.

## Consequences and acceptance

This maps native representations for a known explicit serialization action; it
does not change production serialization or grant general metadata equivalence.
Controls must reject wrong amount, balance, foreign key, status, UUID ownership,
missing/null fields, extra fields, arbitrary nested differences, nonfinite or
fractional money coercions, malformed timestamps and unsupported cases. BA and
QA must review the finite implementation before fresh paired execution can earn
case credit. The sealed v2 packet remains unequal for this case. The two actual
PHP SQLite precision losses remain unequal under this decision.
