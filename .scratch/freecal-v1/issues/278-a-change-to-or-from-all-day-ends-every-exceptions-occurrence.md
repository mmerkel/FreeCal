# 278: A change to or from all-day ends every Exception's Occurrence

**What to build:** decided with the user on 2026-12-13. A Recurring Event made all-day, or made timed again, keeps no Exception and no Excluded Date, as a change of its time doesn't (ADR 0022, 259). Today each keeps its Occurrence where the changed series has one on the date of its original start, re-formed from a time to a date (`Scope::fates`, `core/src/event/scope.rs`; `Loaded::conform_exceptions`, `core/src/event/mod.rs`).

- **Why:** an all-day Occurrence's start is a date, not 09:00, so under ADR 0022's rule ("stays where the changed rule gives an Occurrence with that start") none stays. It leaves no series with timed Exceptions beside all-day Occurrences, no choice of the zone a time's date is taken in, and no re-form from the user's change of kind: two Exceptions can no longer take one day (277's collision).
- **What the user sees:** the scope question counts the Exceptions with values of their own for 258's choice (removed or kept as single Events) and says how many cancelled Occurrences come back, as for a change of the time.
- **What stays:** an incoming Exception is still put into its Recurring Event's form on arrival, a date beside an all-day start (ADR 0022); a change of time zone keeps the Exceptions whose instant the series still has.
- **ADR 0022** amended (line 16, "A change of a Recurring Event's timing keeps what still fits"): a change of kind, to or from all-day, ends every Exception's Occurrence. Ticket 259's parenthesis "a date beside an all-day start" then holds for incoming ones only.
- **Tests that use all-day as their re-form** move to a change of time zone: `the_servers_version_of_an_exception_re_formed_by_an_unsent_change_is_the_same_event` (`core/tests/caldav_sync.rs`, 270) and any in `core/tests/recurrence_scopes.rs`.

Spec: US-42, US-43; "Recurrence". ADR 0022.

**Blocked by:** 270

**Status:** done

**Effort:** S

- [x] A weekly Event at 09:00 with an Exception that has its own title and an Excluded Date, made all-day for "all events": the core counts the Exception for 258's question and one cancelled Occurrence that comes back; the Exception is removed or kept as a single Event as the user chose (test through the core interface, written first and failing)
- [x] The same from all-day to 09:00
- [x] "This and following events" to all-day: only those from the changed Occurrence on
- [x] An Undo of the change brings the Exceptions and the Excluded Date back
- [x] ADR 0022 amended; the re-form tests changed to a change of time zone

## Comments
- 2026-12-15 (from the review of 270): the Undo's box also needs an Exception whose recurrence ID names no Occurrence (a series at 18:00, an Exception of 12 October 08:00): today Ctrl+Z after the change to all-day brings it back at 18:00, in place of the series' own Occurrence. With every Exception ended it must come back at 08:00.
- 2026-12-15 (with the user, from the discussion of 277): no longer a condition for 277, which answers the Undo bug for every path; it stays for what it means for the user. Run it before 277 all the same, so that 277 changes the tests once.
- 2026-12-15, implementation. Started from commit ff0423b9a8fcced02271200476d2232143a04201.
  - Built: a change that makes a Recurring Event all-day, or timed again, ends the Occurrence of every Exception it carries (`Loaded::fates`) and drops every Excluded Date it carries (`Loaded::reshape`, both `core/src/event/scope.rs`), by one question, `Changes::changes_to_or_from_all_day`. The scope question's counts and the write share these steps, so they agree; the window needed no change.
  - Tests through the core interface, written first and failing (`core/tests/recurrence_scopes.rs`): both directions, removed and kept, with two Exceptions and two cancelled Occurrences, and the Undo (`a_change_to_or_from_all_day_ends_every_exception_and_brings_cancelled_ones_back`); "this and following events" (`this_and_following_events_made_all_day_end_only_the_exceptions_from_there_on`); the Undo of the comment above, with 08:00 alone and beside one at 18:00 (`an_undo_of_a_change_to_all_day_gives_an_exception_naming_no_occurrence_its_time_back`).
  - Tests changed: two Exceptions on one day now both end. Moved to an import that changes the time zone, as no edit does: 270's test in `core/tests/caldav_sync.rs`, and `of_a_change_to_an_exception_finds_its_recurring_events_later_change_of_zone` (`core/tests/undo.rs`, until now `…_of_kind`), which the ticket didn't name. `an_undo_that_would_put_two_exceptions_on_one_day_is_a_conflict` (267) makes the series all-day by an import, as only incoming data still puts an Exception on a date.
  - Tests deleted: `an_all_day_recurring_event_made_timed_takes_its_exceptions_and_cancelled_days_along` (the old behaviour) and `an_exception_left_before_the_split_takes_no_date_of_the_new_series` (Exceptions competing for one date at a split, which no edit causes any more).
  - Left as it is: `Loaded::fates` still puts the Exceptions into the changed start's form, though no edit changes a zone today, as ADR 0022's rule covers a change of zone (247 decides whether the user gets one). Strongest con: until then that step changes nothing.
  - Switched-off tests: none turned off or on. Departures from the layout plan: `Loaded::reshape` changes too, for the Excluded Dates. New terms: none. Decisions for review: none.
  - Conformance Breaches: none.
- 2026-12-15: Review of ff0423b..7fd81f5.
  - Fixed: the comments on `Loaded::reshape` and `Changes::changes_to_or_from_all_day` said every cancelled Occurrence comes back; every Excluded Date is dropped, and an Occurrence shows again only where the changed rule gives one.
  - Fixed: ADR 0022 said only an incoming Exception takes a date's form; an Undo puts one into it too.
  - Fixed: the rule "none keeps its original start" stood in both `Loaded::reshape` and `Loaded::fates`; it is now in one place both ask, `Reshape::slots_kept`. Strongest con: the Excluded Dates get Occurrence times they don't use.
  - Fixed: the comment on `Loaded::conformed_exceptions` gave a reason about splits that no edit causes any more.
  - Fixed: tests for two paths without one, both right already: an Exception itself made all-day for the series (`an_exception_made_all_day_for_the_series_gives_it_its_values_and_ends_the_other`), and the Undo of an earlier change to an Exception the change to all-day ended (`an_undo_of_a_change_to_an_exception_asks_where_a_change_to_all_day_ended_it`).
  - Fixed: in the tests, `monday` is `times_on` and replaces two closures that repeated it; `weekly_with_two_exceptions` names its cancelled Occurrences too.
  - Fixed: 259 and 267 say what this ticket supersedes in them.
  - Fixed: the implementation's "New terms: none" left out a function; see below.
  - Declined: `Loaded::fates` still puts Exceptions into the changed start's form, which changes nothing for today's edits: ADR 0022's rule covers a change of zone, and 247 decides on it. Strongest con: code without an effect until then.
  - Follow-up: 283, the count of cancelled Occurrences that come back ignores a changed end of the repeat. Older than this ticket (259).
  - Decisions for review: none.
  - New terms (code only, for approval): `Changes::changes_to_or_from_all_day` (new term), whether a change makes a timed Recurring Event all-day or an all-day one timed; `Reshape::slots_kept` (new term), the original starts at which the changed rule keeps an Occurrence, with its time.
  - Conformance Breaches: none.
- 2026-12-15 (with the user): 283 rewritten and promoted: the count becomes a maximum.
