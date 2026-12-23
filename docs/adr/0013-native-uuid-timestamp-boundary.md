# ADR-0013: Separate exact UUID timestamps from SDK calendar dates

Status: Accepted for the native UUID input boundary. Other date and entropy
contracts remain separate.

## Context

The accepted nine-case PHP identifier characterization includes year 10000,
whose Unix millisecond value is 253402300800000. The SDK calendar carrier cannot
represent that year. The current native identifier also accepts a tiny negative
instant after millisecond truncation turns it into zero.

The runnable `identifier-range-actor-baseline` records both real defects: a
configured wide timestamp produces UUID timestamp zero, and a valid pre-epoch
SDK instant incorrectly produces an epoch UUID. Timestamp edge, single-sample
and actual error-identity controls pass. Other failures in that run belong to
the separately recorded holder-fixture integration work.

## Decision

Expose `UuidTimestamp` with floor-normalized signed Unix seconds and a checked
nanosecond component. Convert to milliseconds using checked integer arithmetic,
rejecting negative instants and values outside the unsigned 48-bit UUID range.
Validate the instant before truncating submillisecond precision.

Add `ClockService::uuid_timestamp()` with a compatible default that samples
`now()` exactly once and normalizes the SDK's signed fractional components.
Custom native clocks may supply a wider exact timestamp through this method.
Identifier generation consumes that selected timestamp once. Preserve its
existing sequence and nonce behavior. Errors retain their actual identity.

Keep `ClockService::now()` as the explicit SDK SQL/event calendar boundary. An
unsupported calendar value must fail there; do not clamp it or fabricate a
replacement date. This decision adds no PHP date parser, format-string runtime,
framework patch, dependency or monetary conversion.

## Limits

This addresses identifier timestamp range and selection. It does not accept
ADR-0007's broader proposed shared date API, PHP subclass formatter hooks,
Ramsey entropy/fraction-bit behavior, all timezone inputs, or SQL/event dates
outside SDK capabilities. The baseline's deliberately different ordinary and
wide clock values are a consumer-routing probe, not advice to configure an
inconsistent production clock. No matched-case credit follows from this ADR.
