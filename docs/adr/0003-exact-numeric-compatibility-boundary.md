# ADR-0003: Preserve the pinned numeric grammar, scale and PHP conversions

Status: Accepted exact BigInt representation; direct dependencies activated
after the sealed test-port gate and first behavioral red. Date: 2026-12-05.

## Context

The pinned `MathService` uses Brick Math 1.0.0 through the locked PHP oracle.
Laravel Rust's native Decimal limits parsing and supplies different default
rounding. The transitive Rust `bigdecimal` 0.4.11 type has an arbitrary-size
coefficient, but its default precision context and parser are also insufficient
as an unchecked substitute. Only the bounded slices recorded in the work plan
have been implemented; complete numeric equivalence remains unverified.

The reproducible [PHP probe](../architecture/probes/php-numeric.php) invokes the
actual isolated MathService and FormatterService. Its
[53 retained observations](../architecture/php-numeric-characterization.json)
record input types/bits, output/error identity, runtime settings, source hashes
and the Composer lock hash. They are additional characterization, not original
test translations or PHP–Rust matches. Run from the workspace root:

```sh
php docs/architecture/probes/php-numeric.php
```

## Decision

Keep exact numeric computation behind the source-derived Math/Formatter public
contracts. Any chosen internal representation must preserve all of the following:

- Arbitrary-size integer coefficients and explicit decimal scale, including
  trailing zeros. The oracle accepts 1,100-digit integers and exponents beyond
  the native framework's ±1,000 parser limit. Actual platform/scale overflow and
  allocation behavior still need bounds characterization; do not promise
  infinite resources or silently impose a fixed decimal precision.
- Source integer/decimal/scientific **and rational** text grammar. Brick's
  `BigDecimal::of('1/2')` yields `0.5`; `'1/3'` throws RoundingNecessaryException.
  Reject underscores, surrounding whitespace, signed denominators and trailing
  newlines as the oracle does. Validate before using a more permissive parser.
- PHP float-to-text conversion at the API boundary. This oracle uses `precision`
  14 and `serialize_precision` -1, with 64-bit PHP integers. For example,
  `1.2345678901234567` becomes `1.2345678901235`, while float `1e-7` produces
  `0.00000010` through `1.0E-7`. Rust's ordinary shortest float display does not
  establish equivalence. Capture exact input bits and the oracle configuration.
- Add/subtract/multiply/divide scale defaults of 64, explicit negative operation
  scales clamped to zero, and truncation toward zero. Preserve resulting zeros
  and scale; `-0.0001 + 0` at scale 2 becomes `0.00`.
- Ceiling/floor and half-up rounding for positive and negative values. Unlike
  other operation scales, a negative round precision throws the actual Brick
  InvalidArgumentException; do not silently clamp it.
- Power's second argument is PHP-cast to an integer and then clamped to zero.
  Negative exponents and the text `hello` therefore yield power zero. Exact
  multiplication precedes output scaling: an intermediate 100-significant-digit
  default context would corrupt the retained 130-place power characterization.
- Formatter minor-unit conversion truncates after scaling by a power of ten.
  Formatter fractional output first requires an exactly integral unscaled value:
  `floatValue('1.0', 2)` yields `0.01`, while `'1.2'` throws. These are distinct
  contracts, even though both accept the same input union.
- Typed source error identity/message/code for invalid syntax, zero division,
  rounding necessary, invalid scale and platform arithmetic boundaries. Generic
  infrastructure or shell errors cannot satisfy these expectations.

Acceptable candidates are an explicit exact coefficient/scale boundary using
arbitrary-size integers, or carefully constrained direct BigDecimal operations
with compatible parsing/formatting and explicit algorithms. Before adoption,
compare both original cases and additional edge probes. Do not use native
Decimal, binary floats, default-context powers/division, or fixed-width integer
storage as internal money arithmetic.

SA reviewed the [concrete numeric plan](../development/numeric-implementation-plan.md)
and its [locked-crate evidence](../development/numeric-crate-evidence.json).
The intended engine is an explicit arbitrary-size BigInt coefficient with a
checked nonnegative source-i64 scale, exact integer rescaling and division, and
source-width exponentiation by squaring. The direct versions are
`num-bigint = 0.4.8`, `num-integer = 0.1.47`, and `num-traits = 0.2.19`.
Their [activation evidence](../architecture/probes/numeric-dependency-activation/execution.json)
records unchanged versions/checksums for all 409 resolved packages and a passing
locked library check. Activation followed the sealed test-port gate and actual
original Math.abs checkpoint 1 red; it does not establish complete arithmetic.

This approves architecture, not arithmetic implementation or demonstrated
equivalence. Float-bit/tie/nonfinite probes, typed external math errors,
byte-capable invalid inputs and replaceable Math/Formatter interface facets
remain required. Runtime settings and native exponent casts need their own
exact adapters; no default 100-digit precision context is used.

## Consequences

The API shell input tags remain transport representations rather than a chosen
money implementation. Legacy floats are accepted only where PHP accepts them;
minor-unit APIs retain integer/text inputs. Additional arithmetic/parser tests
must stay separately accounted from the 288 primary cases.

No arithmetic implementation is authorized until the complete test-port gate.
After that gate, retain a meaningful red failure for each reachable behavior,
implement the smallest compatible operation and compare real observations.
Further characterization is required for nonfinite floats, extreme exponent and
scale overflow, every PHP integer-cast edge and PHP runtime setting differences.


The subsequent [31 safe text probes](../analysis/math-abs-text-boundaries.json)
characterize parser ordering and byte-oriented errors. Validation precedes zero
shortcuts: zero with the largest positive source exponent is accepted, while
scale or expanded-digit overflow still throws the actual NumberFormat error.
Do not allocate the astronomically large nonzero exponent to characterize it.
The invalid-format constructor truncates input to 40 bytes and then ASCII-escapes
individual bytes. Even a split UTF-8 code point therefore produces a valid ASCII
message containing literal `\xNN` sequences. Keep the current UTF-8 error message
transport for that proven constructor; truncate and escape bytes, not characters.
`NumberInput::Text(String)` still cannot express an invalid UTF-8 PHP string such
as raw byte FF. That remains a public-input compatibility gap requiring its own
lossless representation and observation mapping before complete API parity.
