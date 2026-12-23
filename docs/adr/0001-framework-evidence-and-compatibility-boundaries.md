# ADR-0001: Pin framework evidence and explicit compatibility boundaries

Status: Accepted for Phase 1 investigation and test-contract design.
Date: 2026-12-05. Decider: SA, under the user's team authorization.

## Context

Jwallet must port the supplied PHP package, including ORM and extension behavior,
to official Laravel Rust. Copying PHP conventions into Rust or choosing generic
Rust wallet types would lose tested semantics. The framework is new and its
actual APIs differ in transaction, event, relationship and decimal behavior.

## Decision

Use the published `laravel-rust` **0.2.0** crate's bundled source/docs as the
initial framework evidence baseline. Its declared MSRV is **1.99**, edition
2024; local Rust is 1.100.1. Record its archive hash and VCS commit in
`docs/architecture/framework-evidence.json`. This does not yet prove MSRV builds
or accept full framework/backend compatibility. A future Jwallet manifest must
pin the chosen version and test it before a compatibility claim.

Jwallet will remain a library with its own service provider and test application
host. Disable unneeded framework default features; enable database capabilities
and test-only driver features deliberately. Do not rename the library to `app`
or build HTTP endpoints merely to satisfy application-skeleton examples.

Separate exact math/domain contracts from framework persistence, container,
events, cache/locks and model-observation boundaries where the pinned PHP suite
requires replaceability or compatibility behavior. Avoid speculative generic
layers; each boundary needs a concrete upstream contract or test requirement.
Use real database integration for persistence semantics, alongside narrow spies
where original unit tests assert repository boundary calls.

Do not adopt native framework `Decimal` as the wallet arithmetic contract yet.
Although BigDecimal-backed, its parser imposes limits and its `round()` is
half-even. PHP requires explicit half-up and truncation policies. A direct
arbitrary-precision compatibility adapter is a candidate; crate/version and
parsing/rounding rules remain pending executable characterization.

Do not equate framework defaults with compatibility. Preserve lazy wallet
materialization, existing/loaded state, callback-result rollback, nested scope
policy, buffered event flush/failure behavior, overridable models/services and
legacy float/int accessors through explicit tested contracts.

## Alternatives considered

- A plain Rust wallet with a generic command driver: useful for pure math tests,
  insufficient for ORM relations, custom models, singleton identity and hooks.
- Direct framework models/transactions/events/Decimal with default semantics:
  fewer adapters, but known source differences would alter upstream behavior.
- A broad framework fork or patch immediately: premature before characterizing
  which public extension points can satisfy the required contracts.

## Consequences

The team has a version-matched source baseline and a real library integration
route. It must resolve compatibility gaps before dependent translations can be
accepted. Native Memcached support is not listed; caller-owned ambient
transaction introspection needs further investigation. Neither is permission to
remove cases or backend targets. No production wallet behavior is implemented
by this decision. See the framework compatibility evidence for exact limitations.
