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

- Decided with the user (2026-11-29): a stored time reads when it parses; the reader doesn't also compare the value written again with the text, since `a_stored_time_is_written_back_as_the_same_text` checks the write for every form FreeCal stores. A form FreeCal doesn't write but that parses unambiguously (`2026-10-5`) reads, and is written back in FreeCal's form.
- Decided with the user (2026-11-29): **an imported and a stored Event's times are one type, `EventTimes`** (`AllDay { start, end }`, `Timed { start, start_zone, end, end_zone }`, `event/when.rs`, exported for the import's preview), replacing `ImportedWhen` and `EventTimes` and their conversions. Strongest con, accepted: the compiler no longer tells an imported time from a stored one. The interface type `When` became `ShownTimes`, the times as the window shows them in the Display Time Zone, and `EventTimes::to_when` became `to_shown`. The file `event/when.rs` keeps its name, as it also holds `EventFields`, `ServerObject` and `StoredRange`.
- Decision, for review: an all-day row holding a zone doesn't read (`start_zone` or `end_zone`), since writing it back would drop the zone. Strongest con: a check the schema's `CHECK` already makes, so a second place states the rule.
- The Local Store's Event-row reader (`event_fields`, `core/src/store/sql/mod.rs`) reads the five time columns as `EventTimesText` and parses them once through `EventTimes::read`; one that doesn't read stops FreeCal through `malfunction`, naming the column. `EventFields::unreadable_field` checks only the rule now (232 removes it).
- The writers (`history/versions.rs`, `store/sql/journal.rs`), the Journal's hash (`journal/mod.rs`) and the comparison's forms (`comparison/mod.rs`) take the text from `EventTimes::columns`, so what they write and hash is unchanged.
- The uses take the typed values and no longer fail on them: `to_shown`, `instants` and `in_zones_of` are infallible; `rule.rs` lost its parsing helpers; `Loaded::sorted`, `Loaded::rid_of`, `moved_with`, `rule::moved_original`, `rule::moved_dates`, `rule::first_original` and `UidVersions::new` return no error.
- `CoreError::UnreadableEventTime` went with its `ErrorCode` and the window's message (`error.unreadableEventTime`): no time an edit makes needed it, as every time an edit makes comes from typed values.
- Tests: `a_stored_time_or_zone_that_doesnt_parse_stops_freecal` and `a_stored_time_is_written_back_as_the_same_text` (`core/tests/events.rs`); `an_all_day_time_with_a_zone_doesnt_read` (`event/when.rs`). Deleted, as their case can't be built any more: `a_recurring_event_whose_time_doesnt_read_is_an_error` (`comparison/tests.rs`) and `a_rule_under_a_stored_time_that_doesnt_read_reports_the_time_not_the_rule` (`ical/write/tests.rs`); the hostile-store tests of 229 still pass unchanged.
- New terms (new term): **Event Times** (`EventTimes`), an Event's start and end, as all-day dates or as wall times each in its Event Time Zone; **Shown Times** (`ShownTimes`), an Event's times as the window shows them, wall times in the Display Time Zone without zones; **Event Times Text** (`EventTimesText`), the text of an Event's times in their five Local Store columns, as the reader reads and the writers write them. They replace When Columns.
- Switched-off tests: none turned off or on.

Conformance Breaches: none.

2026-11-29: Review of f00a32d..ce13004.

- Fixed: the times' start zone, or none for an all-day Event, was picked out by the same `match` in the window's pinned zone (`Loaded`'s Event, `event/mod.rs`) and the import's (`pinned_zone`, `import/mod.rs`); both use `EventTimes::start_zone` now. Strongest con: one more method on `EventTimes`.
- Fixed: the round-trip test (`a_stored_time_is_written_back_as_the_same_text`, `core/tests/events.rs`) also checks the Change Journal's copy of each edit's previous times (`journal_event_modification`), the second writer.
- Fixed: the hostile-store test (`a_stored_time_or_zone_that_doesnt_parse_stops_freecal`) also stops FreeCal on an all-day Event's `start_at` holding a wall time and `end_at` holding no date; `an_all_day_time_with_a_zone_doesnt_read` checks `start_zone` as well as `end_zone`.
- Declined: the repeated `match` making an excluded date's iCalendar time from `EventTimes` (`ical/write/mod.rs`, `sync/caldav/resource/write.rs`). Two modules with their own `Time`, and `sync/caldav/resource/` goes in the redesign. Strongest con: the shape stays twice until then.
- Declined: `a_stored_time_or_zone_that_doesnt_parse_stops_freecal` repeats the setup of 229's `an_unreadable_stored_time_stops_freecal`, both covering `end_at`. 229's test is the one the first box names and also covers the Occurrences' read. Strongest con: two tests of one case.
- Declined: `EventTimes::start_text` builds all five column texts to return the start. It keeps the text form in one place (`columns`). Strongest con: a few needless allocations per recurrence ID.
- Declined: the glossary entries of ce13004 were added although no box asked for them. The user approved them as Internals terms in that review.
- Decision, for review (from the build, still open): an all-day row holding a zone doesn't read. Strongest con: a check the schema's `CHECK` already makes.
- Follow-up: 234, an Event's times are named Event Times or Shown Times in code. The glossary lists "When" as a word to avoid, but the fields `when`, `recurring_when`, `ReadWhen` and `src/lib/when.ts` keep it.
- New terms: none beyond those of the build, now in the glossary. Method names that the review lists without a glossary term: `EventTimes::columns` (its Event Times Text), `with_walls`, `first_start`/`last_end`, `start_text`, `start_zone`.

Conformance Breaches: none.
