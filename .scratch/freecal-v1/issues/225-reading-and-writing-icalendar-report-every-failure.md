# 225: Reading and writing iCalendar report every failure

**What to build:** The code that reads, writes and compares Event content follows ADR 0021 ("No failure is silent"): `core/src/ical/`, `core/src/event/`, `core/src/comparison/`, `core/src/history/`, `core/src/structured_text.rs`, `core/src/unimplemented.rs`. Ticket of 2026-11-29, from writing the ADR, after 219 and 220 each found a value left out silently.

- Each `.ok()`, `unwrap_or…`, `filter_map`, `let … else { return/continue }` and `Err(_) =>` is either no failure (an attempt with another answer taken, such as a time zone name tried before an offset) or reported by the ADR's order: failing the action where Event content would be lost, else returned to the caller (`DROPPED`, an RFC violation, `LeftOut`, a `Result`), else a Log line.
- `log_violations` (`ical/read/mod.rs`) stays `info`: the Log keeps it since ADR 0021.
- Runs before 186 and 187, which build on the reader and the writer.

Spec: "Untrusted content". ADRs 0017, 0021. `CODING_STANDARDS.md`, "Failures".

**Blocked by:** none

**Status:** ready-for-agent

**Effort:** M

- [ ] Every discard in the files above is no failure or reported; the ticket comment lists each with how, grouped by file
- [ ] Each failure that is newly failed or returned has a test that meets it
- [ ] Each new Log line holding untrusted text is built by a function a test checks

## Comments

Started from commit 75cf271.

Decisions, for review:

- **A value the reader reads past is an RFC violation it returns** (`RfcViolation::Unreadable`, `EndOfAnotherKind`, `ZoneWithoutTzid`, `ical/read/mod.rs`), logged at `info` by `log_violations` as the others are: an empty `UID` (now `Missing("UID")`, as a missing one), a `SEQUENCE` that doesn't read (taken as 0, kept in the tree), a `DURATION` that doesn't read (left out, as `DROPPED` says), a `DTSTART` and `DTEND` of different kinds (the end taken as the start's kind), a `VTIMEZONE` without a `TZID`. Strongest con: the unreadable `DURATION` loses the server's length for good, and the user learns of it only through the Log; failing the whole text instead would keep the Event from the Calendar.

Done in this session (commit after 75cf271):

- `ical/read/mod.rs`, `read_vevent`: an empty `UID` replaced by a new one (`filter(!is_empty)`) is now `Missing("UID")`; the `SEQUENCE`'s `.ok()…unwrap_or(0)` is now `Unreadable("SEQUENCE")`; an unreadable `DURATION` (read returning none, then `drop_dropped`) is now `Unreadable("DURATION")`; `Zones::when`'s date start with a timed end (`end.date()`) and timed start with a date end (`and_time(MIN)`) are now `EndOfAnotherKind`. Tested in `a_value_read_past_is_a_violation`.
- `ical/read/mod.rs`, `unknown_zones` (`let Some(tzid) … else continue`): now `ZoneWithoutTzid`, checked in `read_roots`. Tested as above.
- `ical/write/mod.rs`, `tree_zones` of a kept `VTIMEZONE` (`unwrap_or_default` of its `TZID`): a `VTIMEZONE` without one could be written where a `TZID=""` was used; now `LeftOut::Misplaced`. Tested in `a_kept_vtimezone_without_a_tzid_is_left_out_though_a_tzid_of_none_is_used`.

No failure, as found (no change):

- `ical/read/mod.rs`: `DROPPED`'s `filter_map` (picks the dropped rows); `read_events`' `.flatten()` (none is `ImportNotCalendar`, returned); `read_vcalendars`' BOM `unwrap_or` and parser `.ok()?` (none is returned, the callers fail or decide); `names_in_lower_case`'s `get(..6).unwrap_or(line)` (a short line or one cut mid-character can't start with `BEGIN:`/`END:` either way); `calendar_zone`'s `find_map`/`flatten` (returns none, "if FreeCal can tell"); `Properties::read`/`read_all`/`consume` returning none (the property stays in the tree whole); `exdates`' `flatten`; the text properties' `unwrap_or_default` (an absent `SUMMARY` is an empty title); `into_tree`'s `flatten` (skips the read ones); `Zones::of`'s `filter_map` (a `VTIMEZONE` without `X-LIC-LOCATION` maps nothing); `Zones::utc`'s `unwrap_or(UTC)` (the time is UTC as written); `start_zone.or(end_zone).unwrap_or(display)` (pinned, stored as `zone_pinned`, ADR 0007); `duration.unwrap_or_default()` (no end given: RFC 5545's default); `iana_zone`'s `.ok()`s (attempts in turn); `duration`'s `.ok()?` (returned, see above); `looks_like_html`'s `unwrap_or`s (scanning).
- `ical/mod.rs`, `tree_tzids`' `filter_map` of times: a value that isn't a time gives no time to cover, the `VTIMEZONE` is still written from the start.
- `ical/write/mod.rs`: `to_imported()?` (returned); the calendar level's `unwrap_or_default` (no Events, no level); a `VTIMEZONE` entry that isn't a component (`let … else`, `LeftOut::Misplaced`); the `filter_map` of `ICAL` entries (other prefixes are another writer's, as `caldav:`); `unknown_parameters`' `filter_map` (picks the parameter entries); `times`' empty `let … else return` (nothing to write); `tree_zones`' `iana_zone(…).filter(UTC)` (a zone FreeCal doesn't know keeps its own `VTIMEZONE`; UTC needs none).
- `unimplemented.rs`: `canonical_parameters`' `strip_suffix('"').unwrap_or` (an unclosed quote compares as written); line 336 is a test.
- `structured_text.rs`: every site scans text (`unwrap_or(len)` is "to the end"; an `&…;` that isn't an entity stays as text; blank text gives no lines).
- `event/excluded_dates.rs`, `readable`: a `warn` Log line built by `left_out_line`, tested (ticket 219, which ADR 0021 names right); `starts`' `filter_map` reads ids `readable` kept.

Left, for the next session of this ticket (boxes stay open):

- `ical/write/mod.rs:295`: `rule::written` none while the Event has a stored rule writes no `RRULE`, silently. Proposed: a new `LeftOut` variant (an unreadable rule) with a test.
- `event/rule.rs`: `OccurrenceStarts::of` (and `new`'s `first_start(…).ok()?`, `build(…).ok()?`) treats a stored rule or time that doesn't read as "doesn't repeat" in `span`, `occurrences_in`, `occurrence_at`, `gives_none`, `rule_from`, `rule_until`, `readable`, `written`, `repeat_of`. `written`'s doc makes "a rule FreeCal can't expand shows as its first Occurrence" a state on purpose; decide whether a stored rule that doesn't read fails (the reader stores only rules it expands) or stays that state, reported. Also `until_value`, `moved_original`, `until_wall`'s `start_zone(…).ok()?`, `rule_moved`'s `filter_map` that leaves out a `BYDAY`/`BYMONTHDAY` part it can't move, `set_repeat`'s kept rule `.ok()` falling back to a new rule, `rule_from`'s `unwrap_or(u32::MAX)`.
- `event/mod.rs`: `recurring_when`'s `.ok()` (an unreadable Recurring Event's time pairs Exceptions as if there were no Recurring Event; proposed `Result<Option<…>>` through its 11 callers, `rid_of` and `pair_with_server` with them); `UnsentChange::of_event_row`'s `since` → epoch and `SendFailure::from_stored` → none (Unsent Changes go in 182; decide whether to leave them); `pinned_zone`'s `flatten`; line 563's `unwrap_or(server)`.
- `event/when.rs` (137, 223), `event/recurrence_id.rs:172`, `event/scope.rs` (166, 452, 529, 569, 601, 655, 712, 827), `comparison/mod.rs` (119 `to_imported().ok()` as `recurring_when`; 529), `history/`: not yet checked.

Conformance Breaches: none.

2026-11-29: The user approved the decision for review.

Second session. Started from commit e19732d.

Decisions, for review:

- **A stored rule FreeCal can't expand is an error, `CoreError::UnreadableRule`, everywhere it is read** (`OccurrenceStarts::of` and `Rule::read`, `event/rule.rs`), as an unreadable stored time is `UnreadableEventTime`. The reader stores only rules FreeCal expands (`rule::imported`; the others stay in the Unimplemented Fields), and ticket 216's Store Check holds it, so such a rule is FreeCal breaking its own rule. The state "a rule FreeCal can't expand shows as its first Occurrence" goes, with its two tests (`a_stored_rule_freecal_cant_read_shows_the_first_occurrence_rather_than_failing`, `a_rule_freecal_cant_read_keeps_its_exceptions_through_an_edit`, now `an_edit_of_an_event_whose_stored_rule_doesnt_read_fails_and_changes_nothing`). Strongest con: one broken row fails every Occurrence query whose range it overlaps, so the whole grid shows the error rather than the other Events; that is what an unreadable stored time already does.
- **The writers leave such a rule out, with its excluded dates, and report it** (changed by the user's review, below): the new writer returns `LeftOut::UnreadableRule` (`ical/write/mod.rs`), which its sender logs (ticket 187); the CalDAV writer that goes in 187 writes a fixed `warn` Log line (`rule_to_send`, `sync/caldav/resource/write.rs`). The Event is sent as its first Occurrence rather than not at all, as fixing the row may take a new version of FreeCal. Strongest con: the server's Recurring Event becomes a single Event, and the user learns of it only through the Log.

Done in this session:

- `core/src/error.rs`: `CoreError::UnreadableRule`, `ErrorCode::UnreadableRule`; its message in `src/i18n/en.ts`.
- `event/rule.rs`: `OccurrenceStarts::of` → `Result<Option<_>>`; through it `span`, `occurrences_in`, `occurrence_at`, `gives_none`, `rule_from`, `rule_until`, `written`, `repeat_of` return the error. `readable` goes (its one caller, `carry_exceptions`' "can't be told" arm, `event/scope.rs`, goes with the state). `rule_text`'s kept rule: an unreadable one fails rather than falling back to a new rule. `rule_moved`: an unreadable rule fails rather than staying as it is; a `BYDAY` that doesn't move fails; a `BYMONTHDAY` moved outside 1 to 31 is still left out (no failure: the documented answer, the rule repeats from its start). `until_wall`, `until_value`, `moved_original` return their unreadable times rather than none. `rule_until`'s none no longer covers an unreadable rule, so "this and later" no longer silently becomes "all" (`event/scope.rs`). `rule_from`'s `unwrap_or(u32::MAX)`: no failure, `before` is at most `MAX_COUNTED`. `imported`'s and `OccurrenceStarts::new`'s `.ok()`s: no failure, the reader's attempt (the rule stays in the tree).
- `event/mod.rs`: `moved_with` and `Loaded::pair_with_server` return `Result`, the unreadable time of the Recurring Event rather than "the move can't be told".
- Tests: `a_stored_rule_freecal_cant_expand_is_left_out_with_its_excluded_dates` (`ical/write/tests.rs`), `an_unreadable_stored_rule_is_an_error_not_a_crash` (`core/tests/recurring_events.rs`), the rewritten scope test above; `hostile_event_rows_send_valid_icalendar` (`sync/caldav/resource/tests.rs`) sends without the hostile rule, as before.

Left, for the next session of this ticket (boxes stay open):

- `event/mod.rs`: `recurring_when`'s `.ok()` (proposed `Result<Option<…>>` through its callers); `UnsentChange::of_event_row`'s `since` → epoch and `SendFailure::from_stored` → none (Unsent Changes go in 182; decide whether to leave them); `pinned_zone`'s `flatten`; `unwrap_or(server)` in `pair_with_server`.
- `event/rule.rs`: `start_of_id` returning none for a recurrence ID that isn't a start (`occurrence_at`, `is_from`, `rule_from`, `occurrences_in`'s `filter_map` of Exceptions' IDs): check whether a Normal Form always reads (ticket 215).
- `event/when.rs` (137, 223), `event/recurrence_id.rs:172`, `event/scope.rs` (166, 452, 529, 569, 601, 655, 712, 827), `comparison/mod.rs` (119 `to_imported().ok()`; 529), `history/`: not yet checked.

New terms: none.

Conformance Breaches: none.

2026-11-29: The user approved the first decision of the second session; the second changed to "log and leave the rule out, because fixing can take long (new FreeCal version)", done as above.
