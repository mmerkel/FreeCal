# 240: The Store Check compares an Event Version's derived instants with its times

**What to build:** from the review of 216. Every Event Version stores its derived UTC instants (`start_utc`, `end_utc`) beside its Event Times, for the range query of the window (`store/sql/mod.rs`). They are computed when the row is written (`rule::span`, `core/src/event/rule.rs`, through `EventTimes::instants`) and frozen by 179's trigger, but nothing checks that they agree with the times stored: a row whose instants don't match shows its Occurrences in the wrong weeks or not at all, with no failure.

- The Store Check (`store/check.rs`) reads each Event Version through `event_versions` as 216 does, and reports one whose `start_utc` or `end_utc` isn't the span of its fields, naming the row and the columns, never the values.

Spec: "Local Store"; "Untrusted content". ADR 0018 ("Where the invariants are recorded"). Layout: "Tables (end state)"; "By phase", Not scheduled, 240.

**Blocked by:** 216

**Status:** needs-triage

**Effort:** S

- [ ] The Store Check reports an Event Version whose `start_utc` or `end_utc` differs from its span; a test breaks each by hand and sees it reported
- [ ] Every test through the core interface passes with the check on

## Comments

- 2026-12-01: From the review of 216. Strongest con: the instants depend on the time zone rules FreeCal was built with (`EventTimes::instants`), so after a build with new rules the check reports rows written under the old ones; the ticket has to decide whether that is a malfunction or a re-derivation on open.
