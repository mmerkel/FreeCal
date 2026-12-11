# 268: A Recurring Event's rule is walked once per step, not once per Exception or Excluded Date

**What to build:** from the review of 252. The steps that ask a Recurring Event's rule whether it gives an Occurrence walk it from its first Occurrence, up to `MAX_COUNTED` (50,000 Occurrences: about 5.7 years of an hourly rule), once for each value they ask about:

- The "All events" edit (`Loaded::reshape`, `core/src/event/scope.rs`) asks `rule::occurrence_at` and `rule::gives` once per cancelled Occurrence it carries.
- The edit carrying Exceptions (`Loaded::fates`, `scope.rs`) and the step that finds an Exception's Occurrence (`Loaded::slot_of`, `core/src/event/mod.rs`) ask `rule::occurrence_at` once per Exception.
- Pairing a recurrence ID that comes in (`RecurrenceId::conforming_to`, `core/src/event/recurrence_id.rs`) walks once per Exception whose recurrence ID, in another zone, names the instant of a skipped wall time (ticket 252).

A Recurring Event from a file or a server with thousands of Exceptions or Excluded Dates (see "Untrusted content" in the spec) makes these steps take N × 50,000 steps of the rule: minutes, in which FreeCal doesn't answer. The review of 252 made the reader's `EXDATE`s, `EventSchedule::at` and the "All events" edit's move of the Excluded Dates walk once for all of them (`EventSchedule::original_starts`, `rule::skipped_starts_at`), and only where one names a skipped wall time.

Each of these steps asks the rule once for every value it holds: one walk up to the latest original start asked about, its answers looked up by original start. The window already does this (`rule::occurrences_in`).

Spec: "Untrusted content". ADR 0021. ADR 0022. Layout: "By phase", P2, 268.

**Blocked by:** none

**Status:** done

**Effort:** S

- [x] An "All events" edit of an hourly Recurring Event with 10,000 Excluded Dates, and an import of one with 10,000 Exceptions, each finish within a time a test sets well above one walk (test through the core interface, written first and failing)
- [x] `rule::gives` and `rule::occurrence_at` take every original start a step asks about, or a single-value form calls the batch form, so no step walks once per value
- [x] Each step listed above walks the rule at most once per Recurring Event

## Comments

- From the review of 252. Strongest con: a batch form of each question makes its callers collect their values first, a less direct shape than asking per value, for Recurring Events with more Exceptions or Excluded Dates than any real calendar holds; and a time-bound test is slower and less exact than one about results.
- 2026-12-11 (with the user): approved as written; runs now, after 252 and before the `/simplify` that follows 252, whose range takes it in.
- Started from commit c2c144f2e7aad51fa727a17f923908d868a0a545.
- Implemented. Two tests through the core interface, written first: an "All events" move of an hourly Recurring Event with 10,000 Excluded Dates (`recurrence_scopes.rs`) took 352 s before, an import of 10,000 Exceptions of an hourly Recurring Event whose recurrence IDs in UTC name the instant of a skipped wall time (`import_run.rs`) 445 s; each now takes about a second, under a bound of 30 s. The import's Exceptions repeat the six such instants of an hourly rule: no rule gives more, and a file may hold an Occurrence's Exception many times. The rule's questions take every original start a step asks about (`rule::occurrences_at`, `rule::given`); `rule::occurrence_at` and `RecurrenceId::conforming_to` are single-value forms of the batch forms (`RecurrenceId::all_conforming_to`), `rule::gives` and `EventSchedule::original_start` went unused and are gone. Besides the steps the ticket lists, the reader's conforming of the Exceptions (per UID), the Store Check's form check and Undo's comparison walk once per UID too, one rule for every step that conforms many; the iCalendar writer conforms each Exception alone, as a valid Local Store already holds the form and the rule isn't asked. The window's step looks the skipped original starts up in a set, not a list.
- New terms (code only): `rule::occurrences_at`, `rule::given`, `RecurrenceId::all_conforming_to`, `Loaded::slots_of`, `Loaded::slot_among`.
- Conformance Breaches: none.
