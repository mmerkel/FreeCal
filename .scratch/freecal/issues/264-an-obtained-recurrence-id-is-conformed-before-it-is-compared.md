# 264: A recurrence ID as it came in is put into its one form before anything compares or stores it

**What to build:** from the discussion of the third P2 `/simplify` (on `2c8fc00..b7ee055`), with the user on 2026-12-09. ADR 0022 gives a recurrence ID one stored form, set by the start of its UID's Event that isn't an Exception. Today one type, `RecurrenceId` (`core/src/event/recurrence_id.rs`), holds both that form and a recurrence ID in the form it came in: from the iCalendar reader before `conform_recurrence_ids` (`core/src/ical/read/mod.rs`), and in an `ImportedEvent` (`core/src/import/mod.rs`), which is conformed only to its start in the file, not to the one in the Local Store. The compiler can't tell them apart, so code that may hold an incoming one calls `conforming_to` once more, to be safe. The iCalendar writer (`write_event`, `core/src/ical/write/mod.rs`) does that too, for stored Entry Versions only. A stored recurrence ID in the wrong form is a Local Store Malfunction, but the writer quietly corrects it in what it sends and keeps the row as it is. In release builds the Store Check doesn't run, so nobody sees it (ADR 0021).

- `ObtainedRecurrenceId`: a recurrence ID in the form it came in. The reader makes one from `RECURRENCE-ID`, and `ImportedEvent.recurrence_id` and the resources the CalDAV reader reads hold one. It has no `PartialEq` and no `Ord`, and `EventFields.recurrence_id` can't take one. Its only way out is `conforming_to(start) -> RecurrenceId`, called where the start its UID will have in the Local Store is known (`Loaded::pair`, `core/src/event/mod.rs`; `ImportedEvent::single_beside`; the reader's `conform_recurrence_ids` and `calendar_level_holders`, where they still need to compare).
- `RecurrenceId` then means a recurrence ID in its one form. It is made only by `conforming_to`, `of_original`, `from_window`, and the Local Store's reader (`store/sql/mod.rs`).
- The writer stops correcting. If a stored recurrence ID isn't in the form its UID's start gives (`conforming_to(recurring) != id`), the writer stops FreeCal as a Local Store Malfunction (ADR 0021, case 1; as `From<rusqlite::Error>` does, `core/src/error.rs`), and nothing is sent.
- This check stays after the type comes in, because the type can't vouch for two things:
  - a row read from the Local Store, whose reader makes a `RecurrenceId` from text without knowing the start;
  - a recurrence ID conformed to a start its UID no longer has: after Undo (`left_start`, `core/src/history/undo.rs`), a change for all events (`carry_exceptions`, `core/src/event/scope.rs`, as 259 leaves it) or an import (`write_paired`). Only the Store Check and this check catch one that was missed.
- Where those three paths conform the Exceptions, they do it through one step from 259 (`Loaded::conform_exceptions`). One that doesn't is caught when it's written: before the Snapshot Writer commits (`history/mod.rs`), it checks that each stored Exception of every UID it wrote is in the form of that UID's start, by the Store Check's own rule (`recurrence_id_violations`, `core/src/store/check.rs`), in release builds too. A violation is a Local Store Malfunction, and FreeCal stops before the commit. Strongest con, accepted: one read of each touched UID's current Entry Versions per Snapshot.

Spec: "Recurrence"; "Untrusted content". ADR 0021, ADR 0022. Layout: "By phase", P2, 264.

**Blocked by:** 187, 222, 252, 259, 263

**Status:** ready-for-agent

**Effort:** M

**Version:** 0.2

- [ ] An Entry Version stored with a recurrence ID that isn't in its one form (written with an Unguarded Write) stops FreeCal when the writer builds its resource, and nothing is sent (test written first and failing)
- [ ] Comparing an `ObtainedRecurrenceId`, or putting one into `EventFields`, doesn't compile (a `compile_fail` doctest)
- [ ] A Snapshot that writes a start in another zone and leaves an Exception of its UID in the old form stops FreeCal before it commits, and the Local Store is as before (test through the Snapshot Writer, written first and failing)
- [ ] The writer calls no `conforming_to`; an import, an Incoming Sync and Undo keep passing their tests unchanged

## Comments

- 2026-12-09: the user approved `ObtainedRecurrenceId` (code only).
- 2026-12-15 (with the user, from the discussion of 277): from 277 a recurrence ID is on the Entry Version, and a trigger refuses a second current Exception on one Occurrence. The check before each commit stays for the form, which the trigger can't ask.
- 2027-01-02, with the user (architecture review before part C): into 0.2, before 210. Since 361, `ImportedEvent` is in `core/src/ical/read/` and recurrence IDs from a text get their form in `SettledUid`, so that is where an `ObtainedRecurrenceId` ends, in place of `Loaded::pair` and `single_beside`.
