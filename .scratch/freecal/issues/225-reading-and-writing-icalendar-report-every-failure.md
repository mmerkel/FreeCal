# 225: Reading and writing iCalendar report every failure

**What to build:** The code that reads, writes and compares Event content follows ADR 0021 ("No failure is silent"): `core/src/ical/`, `core/src/event/`, `core/src/comparison/`, `core/src/history/`, `core/src/structured_text.rs`, `core/src/unimplemented.rs`. Ticket of 2026-11-29, from writing the ADR, after 219 and 220 each found a value left out silently.

- Each `.ok()`, `unwrap_or…`, `filter_map`, `let … else { return/continue }` and `Err(_) =>` is either no failure (an attempt with another answer taken, such as a time zone name tried before an offset) or reported by the ADR's order: failing the action where Event content would be lost, else returned to the caller (`DROPPED`, an RFC violation, `LeftOut`, a `Result`), else a Log line.
- `log_violations` (`ical/read/mod.rs`) stays `info`: the Log keeps it since ADR 0021.
- Runs before 186 and 187, which build on the reader and the writer.

Spec: "Untrusted content". ADRs 0017, 0021. `CODING_STANDARDS.md`, "Failures".

**Blocked by:** none

**Status:** done

**Effort:** M

- [x] Every discard in the files above is no failure or reported; the ticket comment lists each with how, grouped by file
- [x] Each failure that is newly failed or returned has a test that meets it
- [x] Each new Log line holding untrusted text is built by a function a test checks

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

Third session. Started from commit 3e860e1.

Decisions, for review:

- **A Recurring Event whose stored time doesn't read is an error wherever its Exceptions are paired against it** (`Loaded::recurring_when`, `event/mod.rs`; `UidVersions::new`, `comparison/mod.rs`), rather than pairing them as if there were no Recurring Event. Loading the Events of a UID fails only when it has Exceptions, so a lone broken Recurring Event can still be deleted. Strongest con: opening, editing or syncing any Event of that UID, its Exceptions too, fails until the row is fixed; that is what an unreadable time already does to the grid.
- **The rule functions' "none when the recurrence ID isn't one" stays, as no failure** (`start_of_id` in `occurrence_at`, `moved_original`, `is_from`, `rule_from`, `rule_until`, `occurrences_in`, `event/rule.rs`). Every Normal Form they get is computed against a Recurring Event (`in_normal_form` gives a date or a wall time without a zone, which `start_of_id` reads), and since the decision above a Recurring Event's time that doesn't read is an error rather than none; without a Recurring Event they give none anyway. Strongest con: the compiler doesn't hold it; a later caller passing a Normal Form computed without a Recurring Event (`…[Europe/Berlin]`) would be treated silently as "not an Occurrence". A Normal Form type that can't hold a zone would hold it, a larger change than this ticket.
- **The Unsent Change fallbacks stay until 192 deletes them** (`UnsentChange::of_event_row`, `event/mod.rs`: a `since` that doesn't read shows as the Unix epoch, a Send Failure that doesn't read as none). Unsent Changes go with their table in 192; `SendFailure::from_stored` is `sync/`, ticket 226's. Strongest con: until 192, a Send Failure the Local Store can't read hides from the window that a change didn't send.

Done in this session:

- `event/mod.rs`: `recurring_when` returns `Result<Option<ImportedWhen>>`; `Loaded::sorted` (and through it `of_uid`, `Opened::load`, `Opened::among`), `rid_of`, `take_exception`, `pair_with_server`, `unsent_change`, `occurrences` and the import's pairing return the error. `event/scope.rs`: its two callers and `rid_of`'s two. Tested in `an_exception_of_a_recurring_event_whose_time_doesnt_read_is_an_error` (`core/tests/recurrence_scopes.rs`).
- `event/when.rs`, `StoredWhen::edit`: a stored time that doesn't read failed nothing and took the new time in the Display Time Zone, losing the Event Time Zones; now `UnreadableEventTime`. Tested in `moving_an_event_whose_stored_time_doesnt_read_fails` (`core/tests/events.rs`).
- `comparison/mod.rs`, `UidVersions::new`: returns `Result<Option<_>>`, as the first decision. Tested in `a_recurring_event_whose_time_doesnt_read_is_an_error` (`comparison/tests.rs`). Layout plan amended (ticket 177's line).

No failure, as found (no change):

- `event/mod.rs`: `pinned_zone`'s `flatten` (an all-day Event has no zone to mention; the schema keeps its zones null); `pair_with_server`'s `unwrap_or(server)` (not moved, the server's Events as they are).
- `event/when.rs`: `zones`' `.ok()` (then `ok_or_else(unreadable)`, returned).
- `event/recurrence_id.rs`: `original_of`'s `.ok()?` (none is returned by `RecurrenceId::read`; the window's becomes `OccurrenceNotFound`, a stored one fails the read).
- `event/scope.rs`: `changes.calendar_id.unwrap_or` (three sites: no Calendar given, it stays); `slot.unwrap_or_else(fields.when)` (no Occurrence named, the Event's own time); `changing.slot.unwrap_or(&was.when)` (the whole Event changed).
- `event/rule.rs`: `start_of_id`'s `.ok()`s (attempts in turn, as the second decision); `occurrences_in`'s `filter_map` of Exceptions' IDs (as the second decision); `strip_prefix("RRULE:").unwrap_or` (an optional prefix); `Until::parse`'s `.ok()`s (none returned, `until_wall` fails); the rest as the second session lists them.
- `comparison/mod.rs`: `entry_group`'s `let … else` (an entry another writer named is the Unimplemented Fields' group).
- `history/`, `ical/server_texts.rs`, `ical/windows_zones.rs`: no site.

Switched-off tests: none turned off or on.

New terms: none.

Conformance Breaches: none.

2026-11-29: The user approved the decisions of the third session.

2026-11-29: Review of 75cf271..7257d8f.

- Fixed: an Exception of a Recurring Event whose stored rule doesn't read was taken as an Event of its own (`Loaded::of_its_own`, `event/mod.rs`, `!matches!(slot_of(…), Ok(Some(_)))`, a discard the ticket's patterns didn't name): opening it showed it without its repeat, deleting it deleted it alone, the Occurrences listed it. `of_its_own` now returns the error, as do its four callers (`take`, `to_event`, `delete`, `occurrences`). Tested in `an_exception_of_a_recurring_event_whose_rule_doesnt_read_is_an_error` (`core/tests/recurrence_scopes.rs`).
- Fixed: a stored time that doesn't read under a rule was reported as `UnreadableRule` (`OccurrenceStarts::new`'s `first_start(…).ok()?` and `until_wall(…).ok()?`, `event/rule.rs`), so both writers would leave the rule out instead of failing. `new` now returns the time's error; `OccurrenceStarts::expand` gives a rule FreeCal can't expand as `UnreadableRule`. Tested in `a_rule_under_a_stored_time_that_doesnt_read_reports_the_time_not_the_rule` (`ical/write/tests.rs`).
- Fixed: the CalDAV writer logged the same line for the rule and for its excluded dates (`rule_to_send`, `sync/caldav/resource/write.rs`); each now has a line of its own, since a patch can send either without the other. `hostile_event_rows_send_valid_icalendar` also checks that the excluded dates are left out.
- Fixed: `an_edit_of_an_event_whose_stored_rule_doesnt_read_fails_and_changes_nothing` and `moving_an_event_whose_stored_time_doesnt_read_fails` checked "changes nothing" with a read that fails either way; they now compare the Event Versions before and after.
- Fixed: `rule_from` and `rule_until` (`event/rule.rs`) flattened an `Option` the `let … else` above already settled, and `rule_until` repeated `until_value`'s formatting; both expand the rule they read and `rule_until` calls `until_value`. `crate::error::CoreError` is imported in both writers.
- Fixed: `occurrences_in`'s `filter_map(start_of_id)` over the Exceptions' Normal Forms carries the reason of the third session's second decision as a comment.
- Listed, no failure (not in the sessions' lists): `event/scope.rs`, `carry_exceptions`' `let (Some(moved), Some(slot)) … else { delete }` (an Exception whose Occurrence the new rule doesn't have is deleted, as its doc says; an unreadable rule or time fails before it); `following`'s `rule_until` none going to `all` (no Occurrence before the one split from: "this and later" is all); `edit_opened`'s `let Some(recurring) … else` (an Exception without its Recurring Event is an Event of its own). `event/mod.rs`, `slot_of`'s `let … else` (no Recurring Event). `event/rule.rs`, the zones' `parse().ok()` then `ok_or_else(unreadable)` (returned); `rule_text`'s `unwrap_or_else(RRule::new)` (a rule of another frequency is replaced, as asked); `rule_moved`'s `UNTIL` `unwrap_or_else` (no new `UNTIL`, the stored one). `structured_text.rs`, `tidy_lines`' `let … else` (blank text gives no lines).
- Declined: the review's Conformance Breach "an unreadable `SEQUENCE` is written back" (`SEQUENCE:abc`). `SEQUENCE` is an entry like any other (`ical/write/mod.rs`), content FreeCal doesn't manage, which `CODING_STANDARDS.md`, "Conformance", accepts as written back unchanged. Strongest con: FreeCal reads it for the revision, so it is half managed; ticket 126, which decides who raises it, would make it a breach.
- Declined: the review's "Conformance Breach ended": a kept `VTIMEZONE` without a `TZID` was written. It is a component kept as received, which the accepted exception covered; the first session leaves it out now (`LeftOut::Misplaced`). Strongest con: the writer now leaves out content the exception says is written back unchanged, which no line of `conformance.md` records.
- Declined: one function for the two writers' `match rule::written(…) { Err(UnreadableRule) => …, written => written? }`. The CalDAV writer goes in 187. Strongest con: until then a change to one is easily missed in the other.
- Declined: logging the CalDAV writer's lines once per Event rather than at every send (ADR 0021, "Once per finding"). The writer goes in 187, and the new writer returns `LeftOut` instead; repeats are ticket 228's. Strongest con: until 187 an Event resent often repeats its line.
- Decision, for review: **ADR 0021 says data the server holds that would be lost is always failed or shown, but the writers leave a rule FreeCal can't expand out with a Log line** (the second session's decision, as the user changed it). Proposed: amend ADR 0021's case 1 to name it: a value FreeCal itself stored broken, whose fix needs a new version of FreeCal, is left out and logged rather than holding back the Event. Strongest con: an exception to "always" invites more; the server's Recurring Event becomes a single Event, and only the Log says so.
- New terms, for review (in neither section of `GLOSSARY.md`): **Unreadable Rule** (`CoreError::UnreadableRule`, `ErrorCode::UnreadableRule`, `LeftOut::UnreadableRule`), a stored rule FreeCal can't expand; **expand** (a rule), to turn it into its Occurrences' starts (`OccurrenceStarts::expand`); **read past** (`RfcViolation::Unreadable`), a value the reader can't read, skips and returns as an RFC violation; `RfcViolation::EndOfAnotherKind`, a `DTSTART` and `DTEND` of which one is a date and the other a time; `RfcViolation::ZoneWithoutTzid`, a `VTIMEZONE` without a `TZID`.

Conformance Breaches: none.

2026-11-29: The user settled the decision for review: not "a value FreeCal stored broken", which would also cover the Conformance Breaches, known gaps a ticket ends, but a Local Store Malfunction, a bug whose damage is kept small. ADR 0021's case 1 says so: an action that can be done without the value is done and reports what it left out at `error`; one that can't, fails; reading the value fails. `rule_to_send`'s two lines are `error` now; ticket 187's comment says its sender logs `LeftOut` at `error`. New term, for review: **Local Store Malfunction**, a stored value its readers can't read though the reader and the Store Check let none in; a bug, unlike a Conformance Breach. The other new terms stay for review.

2026-11-29: Grilling after the review, with the user: a Local Store Malfunction stops FreeCal (ADR 0021, amended), replacing the rule of keeping its damage small. This ticket's code that does what it can without a stored value (`rule_to_send`, `LeftOut::UnreadableRule`, `OccurrenceStarts::new` returning `Ok(None)`, `imported`'s `.ok()??`) and its `error` Log lines stand until ticket 229 replaces them; until then the code and the ADR disagree. Rescue from inside FreeCal is ticket 230.
