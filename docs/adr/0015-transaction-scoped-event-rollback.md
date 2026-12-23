# ADR-0015: Transaction-scoped event rollback

Status: accepted native framework mapping; observable source difference retained.

Actual locked PHP characterization in
`docs/analysis/native-lock-events-reference/review.json` confirms that rollback
purges registered listeners for the queued event class while retaining pushed
closures. A subsequent successful deposit does not reach the original listener.
Explicitly registering that listener again makes the subsequent flush deliver
both the stale rolled-back transaction event and the new event. The SQL rollback
itself is correct; SQLite can reuse the rolled-back transaction identifier.
These are measured framework side effects, separate from the pinned original
suite's assertions.

Retain Jwallet's native transaction-scoped event ownership. Rollback discards
that scope's pending events and preserves application listener registrations.
A later successful transaction dispatches only its own committed event objects.
Native cancellation and commit acknowledgement determine the scope outcome;
there is no retry or replay of a rolled-back movement.

This mapping preserves financial event integrity and the user's requirement for
idiomatic Rust functional architecture. It deliberately does not reproduce the
reference framework's listener-loss/stale-push defect. Keep this difference
visible in comparisons and release notes; it does not receive equality credit.
Original test expectations remain unchanged. A native regression control must
verify a failed transaction followed by a successful movement under the same
registered listener, including actual SQL and event identities.
