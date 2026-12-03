# 256: A recurrence ID has one stored form, compared as text

**What to build:** decided with the user on 2026-12-03 (ADR 0022). Recurrence IDs are stored as obtained and compared in Rust through an Occurrence Key, so one Occurrence can have several texts, the unique index on the current Event Versions lets two Exceptions of one Occurrence pass, and a side of the Event Comparison without its Recurring Event compares by other keys than one with it (ticket 246).

- **One form**, given when a recurrence ID comes in, from a file, a server or the window: with the UID's Event that isn't an Exception, a date beside an all-day start, otherwise the wall time in its start's zone, with the zone; without it, a time with a zone in UTC, and a date or a time without a zone as it came. `RecurrenceId::conforming_to` (`core/src/event/recurrence_id.rs`) becomes that one step. A recurrence ID in another zone is no RFC violation and isn't reported as one.
- **Compared as text:** `RecurrenceId` has `PartialEq` and `Ord`, and no text beside its parsed start, as its text follows from it. A stored text that isn't written as FreeCal writes it is a Local Store Malfunction, so that equal ones are equal in SQL. `OccurrenceKey`, the field `occurrence_key` of a loaded Exception, the keys the Event Comparison and the Undo make (`occurrence_keys`, `keys_of`) and `Kept` go.
- **The time only against the Recurring Event:** the parsed start is private. The repeat rule's steps get the wall time through a function that takes the Recurring Event's times and converts another zone.
- **Where the Event that isn't an Exception changes or goes:** a Recurring Event's Exceptions get recurrence IDs in its new zone or kind, as they do today when its time changes (`carry_exceptions`, `core/src/event/scope.rs`). A UID whose Event doesn't repeat and yet has Exceptions breaks RFC 5545, but imported and synced data is untrusted: when the user changes that Event's zone or kind, makes it repeat, moves it to another Calendar or deletes it, its Exceptions that stay are written in their new form in the same Snapshot. Today deleting it leaves them as they are (`Opened::delete`, `core/src/event/mod.rs`). Two that would then be one Occurrence are settled without stopping FreeCal and without a silent loss; the ticket records how.
- **The Store Check** asks that each current Exception's recurrence ID has the form its UID's Event asks for. It runs in the tests and in debug builds only (ADR 0018). Its query for two current versions of one Occurrence goes, as the unique index holds it.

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
- [ ] An Event that doesn't repeat and has Exceptions with its UID: changing its zone or kind, making it repeat, moving and deleting it each leave a Local Store the Store Check accepts
- [ ] A recurrence ID the server spells in another zone makes no Event Version and no Unsent Change on the next Incoming Sync
- [ ] The Store Check reports a current Exception whose recurrence ID is in another zone or of another kind than its UID's Event, and one alone with a zone other than UTC
- [ ] No `OccurrenceKey` in `core/`; `GLOSSARY.md` loses Occurrence Key and the "Until ticket 256" sentence; comments that cite ADR 0012 cite ADR 0022

## Comments

- 2026-12-03 (with the user): replaces ticket 246. Strongest con, accepted: the spelling as obtained is lost, so a conversion made with outdated time zone rules stays. Storing UTC for an Exception without its Recurring Event is an exception to ADR 0007, accepted because the Local Store then refuses two names of one instant.
- 2026-12-03: no code for Local Stores written before: there are none in use.
- 2026-12-03: the Event that doesn't repeat and has Exceptions was found while writing this ticket, after the grilling.
