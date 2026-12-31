# 257: Excluded dates are wall times in the Event Schedule

**What to build:** decided with the user on 2026-12-03 (ADR 0022). Excluded dates are a set of Normal Forms beside the Event Schedule (`ExcludedDates`, `core/src/event/excluded_dates.rs`). A Normal Form doesn't record which Recurring Event it was computed against, and a stored date beside a timed start reads as midnight and cancels nothing, with no failure (ticket 254).

- The excluded dates are a private set of wall times in `EventSchedule` (`core/src/event/schedule.rs`), beside the times and the rule, midnight for an all-day Event. Their zone and kind are those of the Event's times. They can be set only together with the times they belong to, and an Event that doesn't repeat has none.
- The stored text stays as it is: `2026-10-12T10:00:00`, or `2026-10-12` for an all-day Event, without a zone.
- Reading an Event Version whose excluded dates are of another kind than its start, or that has some without a repeat rule, is a Local Store Malfunction, as one that doesn't read is.
- `NormalForm` goes: the repeat rule's steps (`core/src/event/rule.rs`) take the wall time a `RecurrenceId` gives against the Recurring Event's times (256), and the window gets an Occurrence's recurrence ID in its one form.

Spec: "Untrusted content". ADR 0022; ADR 0021 (case 1). Layout: "By phase", P2, 257.

**Blocked by:** 256

**Status:** done

**Effort:** M

- [x] A stored date beside a timed start, and a stored time beside an all-day start, stop FreeCal with a Malfunction line naming the Stored Row and the field (test written first and failing)
- [x] The Store Check reports such an Event Version, ended ones included
- [x] No code can make an Event whose excluded dates are of another kind than its start, or an Event that doesn't repeat with excluded dates
- [x] An `EXDATE` in UTC, in a third zone, as a date and without a zone cancels its Occurrence, and is written back beside its start in the form RFC 5545 asks for
- [x] An Occurrence the window names by its recurrence ID can be changed, moved and deleted, for a timed and an all-day Recurring Event
- [x] No `NormalForm` in `core/`; `GLOSSARY.md` loses Normal Form

## Comments

- 2026-12-03 (with the user): replaces ticket 254 and ends the `NormalForm` type of 237. Excluded dates with their zone, as recurrence IDs, were weighed and rejected: the zone would be repeated in every entry. Strongest con, accepted: a wall time is a general type, so code inside the Event Schedule and the repeat rule could take an Occurrence's original start for another wall time.
- 2026-12-05 (implement): Started from commit 239e0c2.
- 2026-12-05 (implement): decisions, for review:
  1. `EventSchedule::excluding` on an Event that doesn't repeat is held by a debug assertion, not the type: every caller cancels an Occurrence its rule gave. Strongest con: a release build would drop such starts without a word; a type for the repeating schedule would rule it out, at the cost of a second schedule type through `scope.rs` and `rule.rs`.
  2. `EventSchedule::at` puts the excluded dates into the new times' form by `original_start`, as an incoming `EXDATE` is (ADR 0022); `all` and `following` (`event/scope.rs`) still replace them with the moved starts (`moved_start`) until 259. Strongest con: two rules for one move until 259.
  3. The Event Comparison holds the excluded dates as their stored text, sorted, not a list. Strongest con: a difference shows as one changed text, not as the date added or removed.
  Built: `ExcludedDates` read with its start's kind; `EventSchedule::read` makes a Local Store Malfunction of a date beside a timed start, a time beside an all-day one, or excluded dates without a rule, in the readers and the Store Check alike; `EXDATE` read only beside a rule, written as wall times in the start's zone or dates. Tests: `excluded_dates_not_of_their_starts_kind_stop_freecal` (`store/sql/mod.rs`, written first and failing), `excluded_dates_not_of_their_starts_kind_are_reported` (`store/check.rs`), `an_excluded_date_in_any_zone_or_kind_cancels_its_occurrence` (`tests/recurring_events.rs`), `excluded_dates_are_written_in_the_form_of_their_start` (`ical/write/tests.rs`), `an_occurrence_named_by_its_recurrence_id_from_the_window_changes_moves_and_deletes` (`tests/recurrence_scopes.rs`). No new terms. No switched-off tests turned off or on.
  Conformance Breaches: none.
- 2026-12-06 (with the user): decisions 1, 2 and 3 approved. For 3, the stored text is sorted, each date once and of one form per kind, so equal texts are equal sets.
- 2026-12-06: Review of 239e0c2..c98a1e7.
  - Fixed: an all-day original start at midnight was written out in `original_start`, `moved_start` and, as a round trip through `original_at`, in `EventSchedule::excluding`; one step now does it, `of_start_kind` (`event/recurrence_id.rs`) (new term, code only).
  - Fixed: the doc of `EventSchedule::excluding` said each caller gives only starts its rule gave, but an import gives its `EXDATE`s; it now names both callers, each beside a rule.
  - Fixed: the test helper that sets excluded dates from stored text had the name of `EventSchedule::excluding`, which takes original starts; it is `EventFields::with_excluded` (`event/times.rs`) (new term, code only), beside `with_rule`.
  - Fixed: `excluded_dates_are_written_in_the_form_of_their_start` (`ical/write/tests.rs`) has a start in UTC too, whose `EXDATE`s, from Berlin and a date, are written in UTC (passed at once: the writer already did so).
  - Fixed: Conformance Breach 3 narrowed in 257 (stored excluded dates read only as their start's kind and beside a rule); the implementation's line said none. `conformance.md` says so.
  - Fixed: ticket 259 and its line in the layout plan named `moved_dates` and `moved_normal_form`, gone in 257; they now name `moved_start` and the block that moves the excluded dates in `all` and `following`.
  - Declined: that block is written out twice, in `all` and `following` (`event/scope.rs`), where `moved_dates` was one helper. 259 replaces both with the carry by original start, so a helper would live one ticket. Strongest con: until 259 a fix to one copy can miss the other.
  - Declined: the names `original_at` (the iCalendar time) and `original_start` (the wall time the rule's steps take) don't say which form each gives; both are in the layout plan and their types tell. Strongest con: a reader must look at the signature.
  - Declined: the rewritten Event Schedule entry in `GLOSSARY.md` went beyond the box that removes Normal Form; it moves the Normal Form's content to where the excluded dates now live, following ADR 0022. Strongest con: the user hasn't read the new wording; listed in the report.
  - Declined: the original start as a bare `NaiveDateTime` (Primitive Obsession); the con the user accepted on 2026-12-03.
  - Declined: `EventSchedule::read` names `exdates`, not `rrule`, when both are broken; one column is enough for the Malfunction line. Strongest con: fixing the one named may show the other next.
  - Declined: no Malfunction test for an excluded dates value that isn't text; the one reader, `read_field` (`store/sql/mod.rs`), refuses one of the wrong type for every column, tested on other columns. Strongest con: nothing shows the excluded dates go through it but the code.
  - New terms: `of_start_kind`, `with_excluded`, and from the implementation `Repeating`, `excluding_at`, `excluded_originals`, `RecurrenceId::of_start`, `moved_start` (all code only); "Excluded Date", used in 259 and the layout plan before 257, is in no glossary entry (glossary).
  Conformance Breaches: 3 narrowed (stored excluded dates of the wrong kind or without a rule).
- 2026-12-06 (with the user): **Excluded Date** approved, glossary (Internals, after Original start); the Event Schedule entry now refers to it.
- 2026-12-06 (with the user): an Exception is an Occurrence changed on its own; a cancelled Occurrence is an Excluded Date (`GLOSSARY.md`).
