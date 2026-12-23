# ADR-0010: Observe transaction activity at explicitly mapped level checkpoints

Status: Accepted for the three mapped activity checkpoints in
`WalletTest::test_balance_change_not_persisted` and the two source-reviewed
checkpoints in `CartTest::test_withdrawal` described below.

## Evidence

The original PHP scenario independently asserts that the native connection's
transaction level is zero. The reviewed Rust port independently asserts that its
native connection has no active transaction. Laravel Rust 0.2.0 exposes the
connection-specific Boolean predicate through the reviewed ADR-0006 visibility
patch; it does not expose PHP's numeric nesting-level API.

The actual 34-case run in `docs/qa/wallet-financial-thirty-four-v2/` retained PHP
integer zero and Rust's observed assertion predicate `!active` as Boolean true.
The predicate was the wrong observation target. Rows and events matched for this
case; the independent source assertions passed in all four executions.

## Decision

At those three explicit checkpoint bindings only, observe the actual unnegated
Rust connection-activity Boolean. Preserve the original outer negation and native
assertion. Preserve the actual PHP integer level in its raw report and derive an
explicit comparison activity value using `level != 0`.

Require an actual nonnegative PHP integer and an actual Rust Boolean. Reject
missing, mistyped or unsupported values. This is an activity comparison, not a
numeric nesting-depth measurement. It must not be applied to other numeric or
Boolean checkpoints, callback results, SQL values, errors or metadata.

Keep both original scenarios and their assertions independent. Do not infer a
matched case from the projection alone: all checkpoints, errors, SQL rows and
ordered events must pass their recorded comparison gates. Preserve the failed
observer attempt as historical diagnostic evidence.

## Limit

This does not provide or claim a general Laravel Rust nesting-depth API. Nested
transaction semantics continue to require their own executable contracts and
real connection/task checks.


## Cart withdrawal extension, 2026-12-08

Extend the same finite activity mapping to `CartTest::test_withdrawal` CP1
(initial zero transaction level) and CP14 (final level equal to the captured
initial level). SA, BA and QA read the actual PHP and current Rust assertions:
the native scenario retains its original outer negation and equality assertion.
Observe the actual unnegated SDK connection activity at each corresponding
point. Keep the captured raw PHP numeric level and the raw native Boolean; only
the explicit comparison view derives `level != 0`.

This grants no general int/Boolean conversion and changes no original assertion,
callback decision, numeric amount or transaction nesting behavior. All remaining
case observations must still match independently before case acceptance.
