# ADR-0002: Compile the source-derived suite against explicit API shells

Status: Accepted for the test-port phase. Date: 2026-12-05.

The user authorized all agents to progress beyond Phase 1, retaining the complete
authored/BA-and-QA-reviewed suite gate before wallet behavior. A compilable test
surface is needed to author real assertions while that gate remains closed.

Create the `jwallet` library with edition 2024, declared MSRV 1.99 and exact
`laravel-rust = 0.2.0`, framework default features disabled. Enable database API
support and SQLite only for development tests. Pin resolution in Cargo.lock.
Publishing is disabled while this is an incomplete port.
The checked native `database` feature without any concrete driver fails to
compile in framework 0.2.0. Jwallet therefore exposes explicit `sqlite`,
`postgres`, `mysql`, and `redis` features and defaults to SQLite during this
test-port stage. Only SQLite is currently evidenced; exposed feature names do
not establish backend support. Revisit default feature policy before release.

Initial public shell modules cover source math, formatter, JSON, transaction
state and migration configuration. Numeric input tags preserve PHP integer,
legacy float and exact text identity without parsing or doing arithmetic.
No internal money representation is selected by these input tags. State fields
and snapshots retain insertion order through vectors of keyed entries; do not
replace PHP strict array comparisons with sorted maps.

JSON accepts a node graph so the original recursive-array encoder failure is
represented by an actual cycle, not an injected mock error or null result.
The input graph is structural; its encoder remains unimplemented during this
phase. The error surface distinguishes unimplemented operations from actual
source error identities, so expected-error tests cannot pass on a generic stub.

Math/formatter/JSON tests must use real per-case Laravel applications and resolve
the actual registered package services, preserving the original shared host.
The standalone transaction-state suite uses direct construction as its PHP
counterpart does. Source default math scale is 64. Provider setup is test
infrastructure; registration does not establish that any operation works.

Operation shells return typed Unimplemented errors or panic where their source
contract has no error channel. These are explicitly not meaningful red evidence
or accepted wallet implementation. All translated tests must contain actual
source-derived actions and assertions; test placeholders, ignored cases and
unconditional test failures are forbidden.

Consequences: compile/discovery/review can progress honestly with a red suite.
The later implementation phase must replace every operation shell only after
the full suite author/review gate, then record meaningful red failures per
reachable behavior before implementing that behavior. Framework/provider,
numeric, model/table, fixture and transaction contracts still need their
source-specific tests and cannot be inferred from this scaffolding.
