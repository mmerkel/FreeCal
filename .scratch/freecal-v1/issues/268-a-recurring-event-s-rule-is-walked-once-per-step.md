# 268: A Recurring Event's rule is walked once per step, not once per Exception or Excluded Date

**What to build:** from the review of 252. The steps that ask a Recurring Event's rule whether it gives an Occurrence walk it from its first Occurrence, up to `MAX_COUNTED` (50,000 Occurrences: about 5.7 years of an hourly rule), once for each value they ask about:

- The "All events" edit (`Loaded::reshape`, `core/src/event/scope.rs`) asks `rule::occurrence_at` and `rule::gives` once per cancelled Occurrence it carries.
- The edit carrying Exceptions (`Loaded::fates`, `scope.rs`) and the step that finds an Exception's Occurrence (`Loaded::slot_of`, `core/src/event/mod.rs`) ask `rule::occurrence_at` once per Exception.
- Pairing a recurrence ID that comes in (`RecurrenceId::conforming_to`, `core/src/event/recurrence_id.rs`) walks once per Exception whose recurrence ID, in another zone, names the instant of a skipped wall time (ticket 252).

A Recurring Event from a file or a server with thousands of Exceptions or Excluded Dates (see "Untrusted content" in the spec) makes these steps take N × 50,000 steps of the rule: minutes, in which FreeCal doesn't answer. The review of 252 made the reader's `EXDATE`s, `EventSchedule::at` and the "All events" edit's move of the Excluded Dates walk once for all of them (`EventSchedule::original_starts`, `rule::skipped_starts_at`), and only where one names a skipped wall time.

Each of these steps asks the rule once for every value it holds: one walk up to the latest original start asked about, its answers looked up by original start. The window already does this (`rule::occurrences_in`).

Spec: "Untrusted content". ADR 0021. ADR 0022. Layout: "By phase", P2, 268.

**Blocked by:** none

**Status:** ready-for-agent

**Effort:** S

- [ ] An "All events" edit of an hourly Recurring Event with 10,000 Excluded Dates, and an import of one with 10,000 Exceptions, each finish within a time a test sets well above one walk (test through the core interface, written first and failing)
- [ ] `rule::gives` and `rule::occurrence_at` take every original start a step asks about, or a single-value form calls the batch form, so no step walks once per value
- [ ] Each step listed above walks the rule at most once per Recurring Event

## Comments

- From the review of 252. Strongest con: a batch form of each question makes its callers collect their values first, a less direct shape than asking per value, for Recurring Events with more Exceptions or Excluded Dates than any real calendar holds; and a time-bound test is slower and less exact than one about results.
- 2026-12-11 (with the user): approved as written; runs now, after 252 and before the `/simplify` that follows 252, whose range takes it in.
