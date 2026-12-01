# 238: The writer takes only what the Local Store holds, and reads it back exactly

**What to build:** from the discussion of 216's decisions (with the user, 2026-12-01). One rule: the writer is given only what the Local Store can hold, which is what the reader makes of a text, and the round trip starts from there. Writing it and reading it back gives exactly what went in. Since the reader now interprets what a server sends (it leaves out a second copy, `METHOD`, and storing keeps one revision), a round trip that starts from a text can't be exact, and is dropped.

- **An unreadable `DTEND` is left out** (decided 2026-12-01, option B): the reader no longer keeps a `DTEND` it can't read whole in the Unimplemented Fields beside the end it stores. It reports it (`Unreadable`) and lists it in `DROPPED`, as for a second copy. Today the writer, which always writes `DTEND` from the stored times, leaves the kept copy out as `Repeated` on every write. Con (accepted, as for a second `DESCRIPTION` in 216): a change to that `DTEND` alone on the server is no longer seen; the Original Server Data still holds the whole text.
- **Whole entries only where the reader can fail to read:** a new column of the Property Rules (`PROPERTIES`, `ical/mod.rs`) says whether the reader can leave a managed property whole in the tree. Today that is `RRULE` and `EXDATE` (a rule FreeCal can't expand, with its excluded dates). The writer leaves out any other whole entry of a managed property, written field or not (`UID`, `SUMMARY`, `LOCATION`, `DESCRIPTION`, `DTSTART`, `DTEND`, `RECURRENCE-ID`). Today it writes a whole `ical:SUMMARY` beside an empty title. An entry holding only unknown parameters stays as it is. 186's Store Check of the tree enforces the column. Con: every new managed property has to set it.
- **The round trip starts from the stored side:** the writer's tests that read a text, write it and read it again (`exceptions_and_revisions_read_write_and_read_again_equal` and the like, `ical/write/tests.rs`) go. The writer's read-back (`read_back`, `ical/write/mod.rs`) is the round trip: what goes in is what the Local Store holds, built by hand or read from a Server Text and kept as storing keeps it (`event::latest`). With that, the writer's handling of several revisions of one Occurrence goes, and so does 216's `Misplaced` for a revision without the first's calendar level. The writer refuses two Event Versions of one Occurrence as a caller's bug. Con (accepted by design): nothing checks that the server's text survives whole, only what FreeCal keeps of it.
- **The read-back compares exactly, on every write:** no normalising (216 compares the rule through `rule::imported`), and no skipping when something was Left Out. So every field the Local Store holds must already be in the reader's form, edits included; check that every path that stores a field does so, and fix the test inputs that don't. With the rules above, Left Out happens only for what a valid Local Store never holds, so it's a bug: the read-back panics on any in tests and debug builds.
  - **Release builds** (decided with the user, 2026-12-01): the writer still returns Left Out to the caller, which 187 reports as a bug: to the user as well as in the Log, since the server's copy then lacks what the Local Store holds (ADR 0021). In tests and debug builds the Store Check finds a Local Store holding what the reader never makes, and the read-back panics on a writer bug; an Event that only turns up in real use can still reach the report.
- **The reader drops only what breaks an RFC FreeCal writes to** (agreed 2026-12-01). Check every rule in `DROPPED` against it: a second copy and an unreadable `DTEND` break RFC 5545; `METHOD` breaks RFC 4791 in a CalDAV resource. What the writer sets fresh (`DTSTAMP`, `LAST-MODIFIED`, the `VTIMEZONE`s of zones FreeCal knows) counts as replaced, not dropped. Say so in ADR 0017's "What the reader can't represent exactly".

Spec: "Untrusted content". ADRs 0017 ("What is in the tree", "What the reader can't represent exactly"), 0021. `CODING_STANDARDS.md`, "Conformance". Layout: "By phase", P2, 238.

**Blocked by:** 216

**Status:** ready-for-agent

**Effort:** M

- [x] A `DTEND` the reader can't read is left out, reported and listed in `DROPPED`; the Event keeps its stored end, and the tree holds no `ical:DTEND`
- [x] The Property Rules have a column saying whether the reader can leave a managed property whole in the tree, set for `RRULE` and `EXDATE` only
- [x] The writer leaves out a whole entry of any other managed property, written field or not, and returns it as Left Out; a test with a whole `ical:SUMMARY` beside an empty title sees it
- [x] The writer's tests have no round trip that starts from a text; Server Texts used as input go through `event::latest` first
- [x] The writer refuses two Event Versions of one Occurrence; its revision handling and the `Misplaced` for a revision without the calendar level are gone
- [x] The read-back compares exactly, without `rule::imported` or another normalising, and on every write; it panics on any Left Out in tests and debug builds
- [ ] Every path that stores a field stores the reader's form; every core-interface test passes with the exact read-back
- [x] ADR 0017 says the reader drops only what breaks an RFC FreeCal writes to, and that what the writer sets fresh is replaced, not dropped

## Comments

- 2026-12-01: From the discussion of 216's decisions 3 and 6 and its follow-up on an unreadable `DTEND` (with the user). Runs after 216 while its code is fresh, before 186, whose Store Check of the tree enforces the new column.
- 2026-12-01: The user decided how a release build treats a Left Out (see "The read-back compares exactly").
- 2026-12-01: Started from commit bd47ed2.
- 2026-12-01: First session, stopped at the context budget with the iCalendar layer done (boxes 1 to 6 and 8); box 7 is left for the next `/implement-redesign 238`.
  - **Decision, for review:** two Event Versions of one Occurrence make `write_resource` panic (`assert!`) in every build, as a caller's bug. Con: in a release build it takes the core down where an `Err` would fail only the one send.
  - **Decision, for review:** the reader's rule is general: every managed property not kept whole that doesn't read is left out as `Unreadable` (`Properties::drop_unreadable`, `ical/read/mod.rs`), and `DROPPED` lists each with `UNREADABLE_RULE`, not only `DTEND`. Con: `DROPPED` also lists `UID`, `DTSTART` and `RECURRENCE-ID`, though a `UID` always reads and an unreadable `DTSTART` or `RECURRENCE-ID` refuses the Event whole.
  - **Decision, for review:** a whole entry of a managed property is returned as `LeftOut::Misplaced`, no new variant. Con: a Log line can't tell it from the other misplaced entries.
  - **Decision, for review:** tests of Left Out call `unchecked` (`ical/write/mod.rs`), the writer without its read-back, since the read-back now panics on any Left Out. Con: a second way into the writer, used by tests only.
  - New term: **Kept Whole** (new term), a managed property the reader can leave whole in the tree as a value form FreeCal doesn't model (`PropertyRule.kept_whole`): `RRULE` and `EXDATE`.
  - Rule "every field the Local Store holds is in the reader's form", where it applies. Nothing calls `write_resource` outside its tests until 187, so the core-interface tests pass with the exact read-back without reaching it. Left for box 7, found while orienting, each unchecked or not yet following the rule:
    - Exceptions FreeCal makes store their recurrence ID in the Normal Form, a floating wall time (`NormalForm::to_recurrence_id`, `event/scope.rs:307` and `:487`), which the writer writes in the Recurring Event's zone, so it reads back zoned. RFC 5545 wants a `RECURRENCE-ID` floating only beside a floating `DTSTART`, so the writer can't write it as held: storing it zoned changes ADR 0012's "FreeCal writes the recurrence IDs it makes in the Normal Form". A server's floating `RECURRENCE-ID` beside a zoned `DTSTART` has the same mismatch, from the reader's side.
    - `description_html` of a new Event and of a description edit is `false` (`event/mod.rs:847`, `event/scope.rs:754`), where the reader sets it by `looks_like_html`.
    - Titles, locations and descriptions from edits: whether they lose stray control characters and CRLF as the reader's do (`without_stray_controls`, `escaped_text`).
    - Rules from edits (`rule::rule_for`, the splits in `event/rule.rs:297`, `:333`, `:487`, `set_times` in `event/times.rs:374`): whether their text is what `rule::imported` makes of it.
  - Switched-off tests: none turned off or on. Deleted with the feature: `exceptions_and_revisions_read_write_and_read_again_equal`, `a_revision_without_the_first_ones_calendar_level_is_reported`, `the_read_back_panics_on_an_entry_read_as_another_managed_field` (replaced by `a_whole_entry_of_a_managed_property_is_left_out` and `the_read_back_panics_on_anything_left_out`).
  - Conformance Breaches: none.
