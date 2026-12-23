# ADR-0007: Retain a shared source date value at package boundaries

Status: Proposed architecture; no date API or implementation activated.

## Context

The current ClockService returns the SDK ZonedDateTime. The pinned framework
reexports Jiff with civil years limited to±9999 and bounded zone offsets. The
[seventeen builtin samples](../architecture/probes/clock-value/evidence.json)
and [accepted nine actual Identifier characterizations](../architecture/probes/clock-identifier-nine-acceptance.json)
show valid PHP dates outside that carrier. Actual year10000 generated a real
UUID; native int64-max seconds reached Ramsey range rejection after formatting.
A date subclass supplied the same retained object twice, then changed its third
format result. Its thrown exception and previous object also propagated intact.
An eager instant/string conversion loses these observed operations and identity.

The [consumer impact map](../analysis/clock-date-value-impact-map.md) separately
traces Identifier, events, DTOs, raw attributes and persistence. DTO assembly
samples Clock twice, while purchase synchronization samples once and shares the
result. Model conversion uses format→getTimezone→Carbon; bulk SQL uses the
selected grammar pattern at binding time. These paths must remain distinct.

## Options

Retaining the SDK value everywhere is convenient for existing query/model
integration but cannot carry the demonstrated range or formatter hooks.
Storing preformatted strings and numeric timestamps is simple but samples hooks
at different times, loses the shared referent and narrows the available patterns.
A small owned shared date capability preserves the source operation boundary,
with explicit conversion work for SDK consumers. It requires coordinated API,
fixture and adapter changes and does not provide a PHP date parser by itself.

## Proposed decision

Introduce a package-owned DateValue handle around an owned shared date source.
Clock returns that handle. Cloning handles and event/DTO getters retain the same
referent; they never format, read epoch/timezone, resolve another Clock, or
create a deep date copy. Debug emits an opaque description without invoking
source capabilities. The fake Clock still constructs a fresh date per now call,
matching its pinned fixture; retention does not mean caching all Clock results.

Keep the consumed native operations explicit and fallible: format(pattern),
getTimestamp and getTimezone. A proposed Rust surface uses byte slices/results
for format and an i64 floor-second result for getTimestamp. A zone result must
retain the source zone capability or its actual false result; failure of an SDK
adapter cannot silently become source false/null/UTC. Final method/type names
and the minimal zone carrier require consumer-contract review before API edits.
The handle must support stateful hooks and preserve actual Error identity and
previous handles. Pattern/result bytes are not automatically UTF8 text. Consumers
that require UTF8 or an SDK date perform explicit checked adaptation and record
unsupported inputs as gaps, never fallback output.

Keep DateValue until the actual consumer requests its operation. Identifier
captures both injected Clock and UUID factory handles, calls now once per
generate, passes that exact date value to the factory, then calls the returned
UUID string hook. Do not replace this with the SDK system-time UUID helper.
Source Uu is lexical seconds followed by six microsecond digits; the observed
negative fraction is -1999999, not elapsed microseconds -1. Preserve the actual
format call and bytes before Ramsey-compatible slicing/range logic.

An SDK adapter is explicit and fallible. It must not run automatically in Clone,
Debug, Clock resolution, getters or raw attribute copies. SQL formatting and
model/Carbon conversion remain separate reviewed routes. Framework query dates
that originate from framework now stay SDK values unless their own source
contract requires adaptation. This decision does not widen the approved SDK
patch or replace the framework time implementation.

## Consequences and gates

This preserves measured range, reference and hook behavior and avoids selecting
a bounded instant as the universal package date. It adds a shared handle and
fallible consumer adapters. Send/Sync requirements must be justified by the
framework boundary; reference sharing alone does not prove concurrent safety.
No internal state lock may be held while invoking a replaceable source hook.

Before implementation, author and review source-derived Rust controls for
retained aliases, no eager calls in clone/debug/getters, exact pattern/call order,
raw bytes and thrown/previous identity. Record runnable wrong-behavior reds.
Migrate the Clock/event/DTO/raw-attribute/fake-helper surfaces together without
changing original assertions or scalar timestamp comparisons. Preserve five
direct date-fixture originals and the separately mapped fixture/query regressions.

The nine accepted PHP characterizations do not establish default Clock timezone
integration, full formatting/parsing, malformed Uu handling, configured UUID
string hooks, deterministic entropy or process-static/fork/overflow behavior.
Those need their own bounded executable evidence before implementing/claiming
the corresponding contract. In particular, native process/app timezone is not
proven by an explicitly UTC probe, and the second shared UUID fraction0 sample
does not prove overflow absent. No wallet original match or full backend parity
is added by this ADR. APIs and behavior remain unimplemented until TDD gates pass.

Related decisions: [ADR-0002](0002-test-port-api-shells.md),
[ADR-0004](0004-configured-records-and-native-host-boundaries.md),
[ADR-0005](0005-model-capabilities-and-nullable-relations.md), and
[ADR-0006](0006-sdk-transaction-state-compatibility-patch.md).
