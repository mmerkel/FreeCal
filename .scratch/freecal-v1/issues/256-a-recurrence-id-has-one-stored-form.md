# 256: A recurrence ID has one stored form, compared as text

**What to build:** decided with the user on 2026-12-03 (ADR 0022). Recurrence IDs are stored as obtained and compared in Rust through an Occurrence Key, so one Occurrence can have several texts, the unique index on the current Event Versions lets two Exceptions of one Occurrence pass, and a side of the Event Comparison without its Recurring Event compares by other keys than one with it (ticket 246).

- **One form**, given when a recurrence ID comes in, from a file, a server or the window: with the UID's Event that isn't an Exception, a date beside an all-day start, otherwise the wall time in its start's zone, with the zone; without it, a time with a zone in UTC, and a date or a time without a zone as it came. `RecurrenceId::conforming_to` (`core/src/event/recurrence_id.rs`) becomes that one step. A recurrence ID in another zone is no RFC violation and isn't reported as one.
- **Compared as text:** `RecurrenceId` has `PartialEq` and `Ord`, and no text beside its parsed start, as its text follows from it. A stored text that isn't written as FreeCal writes it is a Local Store Malfunction, so that equal ones are equal in SQL. `OccurrenceKey`, the field `occurrence_key` of a loaded Exception, the keys the Event Comparison and the Undo make (`occurrence_keys`, `keys_of`) and `Kept` go.
- **The time only against the Recurring Event:** the parsed start is private. The repeat rule's steps get the wall time through a function that takes the Recurring Event's times and converts another zone.
- **Where the Event that isn't an Exception changes or goes:** a Recurring Event's Exceptions get recurrence IDs in its new zone or kind, as they do today when its time changes (`carry_exceptions`, `core/src/event/scope.rs`). An Exception naming no Occurrence of its Recurring Event's rule takes its form all the same.
- **No Exceptions beside an Event that doesn't repeat** (RFC 5545; decided with the user on 2026-12-03). An import makes each such Exception a single Event with no recurrence ID and a UID derived from its UID and recurrence ID, the same for the same file. An Incoming Sync makes such a resource an Ignored Resource, with its Log line (ADR 0019, ADR 0021), and writes nothing to the server. Today they are stored beside the Event and shown as Events of their own, and deleting the Event leaves them (`Opened::delete`, `core/src/event/mod.rs`).
- **The Store Check** asks that each current Exception's recurrence ID has the form its Recurring Event asks for, and that no UID has an Event that doesn't repeat and Exceptions. It runs in the tests and in debug builds only (ADR 0018). Its query for two current versions of one Occurrence goes, as the unique index holds it.

Spec: "Undo"; "Untrusted content". ADR 0022; ADR 0018 ("Where the invariants are recorded"); ADR 0019; ADR 0020. Layout: "By phase", P2, 256.

**Blocked by:** 255

**Status:** ready-for-agent

**Effort:** M

- [ ] An imported and a synced Exception whose recurrence ID is in UTC, in a third zone, a date or without a zone is stored in its Recurring Event's zone (tests through the core interface, written first)
- [ ] An Exception imported alone, then an updated one naming the same instant in UTC or another zone, with "update existing", leaves only the updated one (written first and failing)
- [ ] An Exception stored alone can be changed and deleted from the window; a date, a time without a zone and a time with a zone are three Occurrences
- [ ] The Local Store refuses a second current Exception of one Occurrence (test at the schema)
- [ ] Undoing the import of a Recurring Event brings back the Exception that was stored alone, also when the two spell its recurrence ID differently
- [ ] The later changes of an Undo are found when the Recurring Event arrived or went between the Snapshots compared
- [ ] A change of the Recurring Event's zone gives its Exceptions their new recurrence IDs; against a change of one of them on the other side it is a Conflict
- [ ] An imported file with an Event that doesn't repeat and two Exceptions gives three single Events, the two without recurrence IDs; importing it again with "update existing" finds them
- [ ] An Incoming Sync of such a resource stores nothing of it, writes a Log line once, sends nothing, and takes it in once the server's version has no such Exceptions
- [ ] An Exception whose recurrence ID names no Occurrence of its Recurring Event's rule is stored in its zone
- [ ] A recurrence ID the server spells in another zone makes no Event Version and no Unsent Change on the next Incoming Sync
- [ ] The Store Check reports a current Exception whose recurrence ID is in another zone or of another kind than its UID's Event, and one alone with a zone other than UTC
- [ ] No `OccurrenceKey` in `core/`; `GLOSSARY.md` loses Occurrence Key and the "Until ticket 256" sentence; comments that cite ADR 0012 cite ADR 0022

## Comments

- 2026-12-03 (with the user): replaces ticket 246. Strongest con, accepted: the spelling as obtained is lost, so a conversion made with outdated time zone rules stays. Storing UTC for an Exception without its Recurring Event is an exception to ADR 0007, accepted because the Local Store then refuses two names of one instant.
- 2026-12-03: no code for Local Stores written before: there are none in use.
- 2026-12-03 (with the user): an Event that doesn't repeat with Exceptions was found while writing this ticket. Storing it and rewriting its Exceptions when the Event changed was rejected: it keeps a broken form in the Local Store and special cases in the code. Splitting it on a writable server was rejected too: the server's version would have to be stored to compare against, FreeCal never writes to repair a resource (ADR 0019), and Events with guests can't be written. Strongest con, accepted: such an Event from a server doesn't show in FreeCal, and only a Log line says so.

- 2026-12-05: Started from commit 742d8f2.
- 2026-12-05 (first session, stopped at the context budget): built the type and its callers, without the import split, the Ignored Resource or the Store Check.
  - Done: `RecurrenceId` (`event/recurrence_id.rs`) holds only its parsed start, private but for the writers' `original()`, equal and ordered by its text (`to_text`). `read` refuses a stored text not written as FreeCal writes it; `from_window` and `of_original` put a recurrence ID into its one form; `conforming_to(start)` is that one step, against the Event that isn't an Exception or, with none, UTC for a zoned time. `OccurrenceKey`, `occurrence_key`, `occurrence_keys`, `keys_of`, `Kept` and the `occurrence_key` field of a loaded Exception are gone; `UidVersions`, `UidOutcome` and the Undo's sides are keyed by `Option<RecurrenceId>`; `CombinedEventKey` derives `PartialEq`. Pairing on import and Propagate (`Loaded::pair`) conforms both sides against the start the write leaves. The reader reports only a recurrence ID of another kind, not of another zone. `carry_exceptions` writes every carried Exception in the changed Event's form. The window gets an Occurrence's recurrence ID in the one form (with its zone).
  - Left: (1) turn on and rewrite the 16 tests marked `until ticket 256` (`grep -rn "until ticket 256" core/`) as this ticket's boxes; those that write a stored text like `T9:0:0` need it in the one form; (2) an import of an Event that doesn't repeat with Exceptions gives single Events with derived UIDs; (3) an Incoming Sync makes such a resource an Ignored Resource; (4) the Store Check's form check and the two-versions query's removal (`store/check.rs`, the test `two_event_versions_of_one_occurrence_are_reported`); (5) the schema test of the unique index; (6) `GLOSSARY.md` and the ADR 0012 citations (last box); (7) the ADR's choice among Occurrences at one instant (skipped and repeated hour) isn't built: conversion is by instant only.
  - Switched off until ticket 187: the 7 byte-for-byte tests of the patcher (`sync/caldav/resource/tests.rs`), as it keeps recurrence IDs as obtained, which ADR 0022 ends, and 187 deletes it.
  - Conformance Breaches: none.
