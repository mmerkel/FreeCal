# 231: An Event's stored times are parsed once, when read

**What to build:** follow-up to 229, decision 1, from its discussion of 2026-11-29. Today the Local Store's Event-row reader (`event_fields`, `core/src/store/sql/mod.rs`) checks that an Event's stored values read (`EventFields::unreadable_field`, `core/src/event/when.rs`) but hands them on as text, which every use parses again. So each value is parsed twice, and what "reads" means is written down twice: a use that learns a new rule without `unreadable_field` would turn a Local Store Malfunction into an error returned. This ticket does the times; 232 the rule.

- The reader parses the start, the end and their zones once, into typed values (`StoredWhen`, `core/src/event/when.rs:62`, holds them parsed, not as `String`); a value that doesn't parse stops FreeCal as today (`malfunction`).
- The time checks of `unreadable_field` go: the parse in the reader is the check.
- The code that uses an Event's times takes the typed values and no longer fails on them. `CoreError::UnreadableEventTime` goes, with its `ErrorCode` and the window's message, unless a time FreeCal makes from an edit still needs it; then it stays for that alone and the ticket comment says where (229, decision 3).
- What the writers send and what the Local Store holds is unchanged: a stored time writes back as the same text.
- Runs after 226 and before 179, so the tickets from 179 on build on parsed values.

Spec: "Untrusted content". ADR 0021. `CODING_STANDARDS.md`, "Failures".

**Blocked by:** none

**Status:** done

**Effort:** M

- [x] The hostile-store tests of 229 for a time or zone (`core/tests/events.rs`, `core/tests/recurrence_scopes.rs`) still find FreeCal stopped, naming the field
- [x] No use of an Event's stored times returns `UnreadableEventTime` (`grep -rn UnreadableEventTime core/src` finds only what an edit makes, or nothing)
- [x] A round-trip test finds every time format FreeCal stores (all-day date, wall time with zone) written back as the same text

## Comments

Started from commit f00a32d.

Built (2026-11-29):

- Decision, for review: **a stored time reads only when it writes back as the same text.** The reader parses each column and compares the value written again with the text (`StoredWhen::read`, `core/src/event/when.rs`), so a lenient parse (`2026-10-5T09:00:00`, a zone in the wrong case) stops FreeCal as a value that doesn't parse does, and every time read writes back unchanged. Strongest con: a Local Store edited by hand or another tool in a form chrono would accept now stops FreeCal where it read before; no real Local Store exists yet.
- Decision, for review: **`StoredWhen` stays a type of its own, with the shape of `ImportedWhen`** (`AllDay { start, end }`, `Timed { start, start_zone, end, end_zone }`), rather than one type for both. Strongest con: two identical enums with conversions between them (`StoredWhen::imported`, `StoredWhen::to_imported`); merging them is a follow-up for `/code-review` to file or not.
- Decision, for review: an all-day row holding a zone doesn't read (`start_zone` or `end_zone`), since writing it back would drop the zone. Strongest con: a check the schema's `CHECK` already makes, so a second place states the rule.
- The Local Store's Event-row reader (`event_fields`, `core/src/store/sql/mod.rs`) reads the five time columns as `WhenColumns` and parses them once through `StoredWhen::read`; one that doesn't read stops FreeCal through `malfunction`, naming the column. `EventFields::unreadable_field` checks only the rule now (232 removes it).
- The writers (`history/versions.rs`, `store/sql/journal.rs`), the Journal's hash (`journal/mod.rs`) and the comparison's forms (`comparison/mod.rs`) take the text from `StoredWhen::columns`, so what they write and hash is unchanged.
- The uses take the typed values and no longer fail on them: `to_when`, `instants`, `to_imported` and `in_zones_of` are infallible; `rule.rs` lost its parsing helpers; `Loaded::sorted`, `Loaded::rid_of`, `moved_with`, `rule::moved_original`, `rule::moved_dates`, `rule::first_original` and `UidVersions::new` return no error.
- `CoreError::UnreadableEventTime` went with its `ErrorCode` and the window's message (`error.unreadableEventTime`): no time an edit makes needed it, as every time an edit makes comes from typed values.
- Tests: `a_stored_time_or_zone_not_as_freecal_writes_it_stops_freecal` and `a_stored_time_is_written_back_as_the_same_text` (`core/tests/events.rs`); `an_all_day_time_with_a_zone_doesnt_read` (`event/when.rs`). Deleted, as their case can't be built any more: `a_recurring_event_whose_time_doesnt_read_is_an_error` (`comparison/tests.rs`) and `a_rule_under_a_stored_time_that_doesnt_read_reports_the_time_not_the_rule` (`ical/write/tests.rs`); the hostile-store tests of 229 still pass unchanged.
- New term: **When Columns** (`WhenColumns`), the text of a `StoredWhen`'s five columns in the Local Store, as the reader reads and the writers write them.
- Switched-off tests: none turned off or on.

Conformance Breaches: none.

