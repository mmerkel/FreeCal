# 219: Excluded dates are a set

**What to build:** A Recurring Event's excluded dates are held as one comma-separated text (`EventFields.exdates`, `core/src/event/when.rs`; the `exdates` column), so every reader that compares or changes them has to split, sort and drop repeats itself: the Event Comparison does (`Times::form`, `core/src/comparison/mod.rs`, through `rule::exdates_of` and `split_ids`, made `pub(crate)` for it), the edits by scope do (`core/src/event/scope.rs`), the reader and the writer do. Found by `/simplify` over 174 to 177; decided with the user on 2026-11-28.

- **The field:** a set of excluded dates, each in the form the rule code uses today, read once where the row is read, as the recurrence ID is (`RecurrenceId`'s `FromSql`); equality of two sets falls out of the type, and `Times::form` writes the set as it is.
- **The column** stays text, in one canonical order (sorted, no repeats), written from the set; a value that doesn't read fails the read as an unreadable recurrence ID does (ticket 215).
- **Not here:** the window never sees the excluded dates; no interface type changes. No data from older versions (no real Local Store).

Spec: "Untrusted content". ADRs 0012 (recurrence IDs as obtained, for the excluded dates in their Normal Form), 0019 ("Whether the server changed"). Layout: "By phase", P1, 219.

**Blocked by:** none

**Status:** done

**Effort:** S

- [x] `EventFields`' excluded dates are a set; no code outside the store and the reader splits or joins their text
- [x] The column holds them sorted without repeats; a test writes a set in another order with a repeat and reads the canonical text back
- [x] A stored value that doesn't read fails as an unreadable time does, with a test
- [x] The Event Comparison's test `excluded dates compare as a set` (177) passes without `split_ids` in `comparison/`

## Comments

- 2026-11-28: From the grilling on `/simplify`'s skipped items. Not in 178, which is already the largest ticket; the column stays text, so nothing ties it to 178's table. Strongest con: one more ticket before 178.
- 2026-11-29: Started from commit 65344d9.
- 2026-11-29: Built.
  - **Decision** (approved 2026-11-29): reading the stored text ignores spaces and empty entries, as the old split did, and fails on any entry that isn't a recurrence ID naming a start (a date or a wall time with no zone). Strongest con: two different texts read as one set, so the column isn't the only form a set can take; FreeCal itself only writes the canonical text.
  - **Decision** (changed by the user 2026-11-29: no silent drop): a recurrence ID added in code (from a Normal Form) that doesn't name a start is left out, so the set's invariant holds by construction, and the Log says so (`left_out_line`, tested by `a_recurrence_id_that_names_no_start_is_left_out_and_logged`).
  - **Decision** (approved 2026-11-29): the hostile-row tests of the writer and the CalDAV resource (`hostile_fields_and_entries_cant_change_the_structure`, `hostile_event_rows_send_valid_icalendar`) no longer set hostile excluded dates, and their `EXDATE` assertions went: the type can't hold such text, so the check moved to the read (`an_unreadable_excluded_date_is_an_error_not_a_crash`). Strongest con: no writer test meets hostile excluded dates any more, so the safety rests on the set's read alone.
  - New term (approved 2026-11-29): **Excluded Dates** (`ExcludedDates`, `core/src/event/excluded_dates.rs`), a Recurring Event's cancelled Occurrences as a set of their recurrence IDs in the Normal Form, each naming a start; the Local Store keeps them as one text, sorted, each once.
  - Tests: `the_excluded_dates_are_stored_sorted_and_each_once` and `an_unreadable_excluded_date_is_an_error_not_a_crash` (`core/tests/recurring_events.rs`); `excluded_dates_compare_as_a_set` passes with the Event Comparison writing the set's IDs.
  - Switched-off tests: none switched off or on.
  - Conformance Breaches: none.
- 2026-11-29: Review of 65344d9..89d39bc.
  - Fixed: moving the excluded dates with the Recurring Event in the edits by scope ("every Occurrence" and "this and the following") dropped them silently when the first start of the old or new time didn't read (`ExcludedDates::filter_map` over `rule::moved_original`). The shift is now worked out once, and such a time fails the edit (`rule::moved_dates`, `core/src/event/rule.rs`); `ExcludedDates::filter_map` is gone. Not reachable today (both times are read and checked before), so no new test. Rule "no silent drop", the places it applies to the excluded dates: adding one (`ExcludedDates::with`, `FromIterator`) logs what it leaves out; the stored text fails the read; moving them fails the edit; `ExcludedDates::starts` skips nothing, since every member names a start.
  - Fixed: the comment on the cancelled Occurrences' starts for the writers (`rule::cancelled_starts`) no longer says unreadable ones are left out.
  - Declined: `rule::cancelled_starts` is a Middle Man over `ExcludedDates::starts`. It is the open entry point the rule module names for the writers; strongest con: one more hop.
  - Declined: the set is keyed by text, so a hostile stored text can hold `2026-10-12` and `2026-10-12T00:00:00`, two members naming one start. FreeCal never writes both (a Recurring Event is all-day or not), and both cancel the same Occurrence. Strongest con: the writers may then send that start twice.
  - Declined: `ImportedEvent.exdates` is `pub(crate)` beside `pub` fields; the type is `pub(crate)`, so the field must be. Strongest con: mixed visibility in one struct.
  - Declined: the test of the left-out recurrence ID checks the Log line's text, not that it is logged, as other Log tests do. Strongest con: removing the `log::warn!` call wouldn't fail a test.
  - Declined: `occurrences_in` skips an Exception's recurrence ID that names no start: Exceptions, not the excluded dates, outside this ticket.
  - New terms: none beyond **Excluded Dates** (approved).
  - Conformance Breaches: none.
