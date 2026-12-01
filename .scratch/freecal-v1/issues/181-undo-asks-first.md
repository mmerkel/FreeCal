# 181: An Undo asks first about what it leaves out

**What to build:** The second part of old ticket 147 (`git show design/snapshot-line:.scratch/freecal-v1/issues/147-undo-and-redo-are-snapshots.md`): an Undo that can't take back every Event reports what it would leave out and why, writing nothing, and the caller then asks for the rest or for all over the later changes (ADR 0020, "Asking first"). Also an Undo limited to one UID, and moves with one side that can't be written. The core interface reports; the window shows it in plain words in 183.

- **Left out** (`LeftOut { key, reason }`, replacing 180's refusal): an Event in a Conflict the comparison can't combine, with its Occurrences and, for each, the first Snapshot after the taken-back one that changed it (its origin and, for the user's own, what the user did), so the window can name it and, for an Incoming Sync Snapshot that replaced the Event, offer its restore (191); an Event in a Calendar marked read-only or removed, naming the Calendar and which. Then the caller asks for the Undo of the rest, or "… all over the later changes" (`OnConflict::Win(Theirs)`): the Undo records that it was made over a later change. Where nothing is left out, it is made at once, as in 180.
- **Limited to one UID** (ADR 0020, "Limited to one Event"): `snapshot.undo_uid`, `CHECK (undo_uid IS NULL OR origin = 'undo')`; the Undo takes back that UID's Events in every Calendar the Snapshot spans and otherwise behaves as any Undo. Refused where the Snapshot didn't change that UID. A Snapshot partly taken back stays in effect for Ctrl+Z, which takes back the rest. Ctrl+Z is never limited. The Store Check gains: a limited Undo's UID was changed by the Snapshot it takes back.
- **A move with one side that can't be written** (ADR 0020, the section of that name): a Snapshot of `MovedBetweenCalendars`, or an Undo of one, with one side read-only or removed is reported as a move with that side left out, with what taking back the other side does (restore the Event in the origin, or delete it from the target); never as a create or a delete, also when the UID has Event Versions in one Calendar only because the other was removed.
- **Ctrl+Z and redo** pass over a Snapshot, or an Undo, of which every Event still in effect is in a Calendar marked read-only or removed, and one whose Undo would change nothing (as when the server has since deleted an Event the Snapshot created; added 2026-12-01 from the review of 180), checked at each call.
- **Events with guests** are undone and redone like any Event (ADR 0020, "Events with guests").

Spec: US-81, US-146, US-150; "Calendar History". ADR 0020 ("Asking first", "Ctrl+Z", "Redo", "Limited to one Event", "A move with one side that can't be written", "Read-only Calendars", "Events with guests"). Layout: "Tables (end state)" (`snapshot.undo_uid`); "By phase", P2, 181.

**Blocked by:** 180

**Status:** done

**Effort:** M

**Switched-off tests:** turns on and rewrites, to the new Undo, every test 180 switched off with "until ticket 181" (the undo of a sync in `caldav_sync.rs`, `caldav_send.rs`, `caldav_first_sync.rs`, `guests.rs`); the guests test now asserts that the Event with guests is taken back.

- [x] What an Undo leaves out is reported with why before anything is written; the rest, or everything over the later changes, is taken back on request, and the Undo records which
- [x] An Undo limited to one UID takes back that UID's Events in every Calendar the Snapshot spans; refused for a UID the Snapshot didn't change; Ctrl+Z then takes back the rest
- [x] A move into a read-only Calendar is restored in its origin only; a move whose origin, and one whose target, was removed is reported as a move
- [x] Ctrl+Z passes over a Snapshot only in a read-only Calendar, and reaches it again after the mark is removed
- [x] Ctrl+Z passes over a Snapshot whose Undo would change nothing (an Event it created, deleted on the server since) and takes back the change before; redo passes over an Undo whose redo would change nothing
- [x] Tests through the core interface: an Undo leaving out an Event changed later by the user, then the rest, then over the later changes; an Undo limited to one Event of a move and of an import
- [x] The tests 180 switched off are on again, against Radicale where they were; an undo and a redo in a server Calendar reach the server

## Comments

- 2026-12-01 (implementation): Started from commit 7f870ba.
  - **Decision, for review:** a Snapshot is in effect per Event (Calendar and UID), not per UID: an Undo takes back exactly the Events it changed, so an Undo that left out a read-only Calendar's Events takes them back once the mark is removed, as ADR 0020's "Read-only Calendars" asks. Strongest con: ADR 0020 speaks of "some UID it changed", not of a Calendar and UID.
  - **Decision, for review:** which Events an Undo took back is read from the Event Versions it began or ended (`Store::undo_uids`), with no stored list. Strongest con: an Event the Undo didn't need to change (already as before) stays in effect, so asking for it again gives `UndoChangesNothing`, not `SnapshotTakenBack`; Ctrl+Z passes over it as an Undo that would change nothing.
  - **Decision, for review:** a Conflict's `later_changes` names every Occurrence of the Event changed since the Snapshot, each with the first later Snapshot that changed it, not only the Occurrences that conflict. Strongest con: it may name an Occurrence the comparison would have combined.
  - **Decision, for review:** the column `snapshot.undo_over_later_change` records that an Undo won a Conflict, set only when one was won, not whenever the caller answered "all over the later changes". Strongest con: the answer itself, given where nothing conflicted, leaves no trace; the layout plan didn't have the column.
  - **Decision, for review:** a removed Calendar is found only for a move (its Event Versions go with it, ADR 0018), so a removed Calendar outside a move is never reported: its Events are gone from the Snapshot. A move's sides are counted per Calendar, as a move into a Calendar holding its UID gives the Event a new one. A move side's `LeftOut` key is the side that is taken back. Strongest con: an Undo of a non-move Snapshot spanning a removed Calendar says nothing about it.
  - **Decision, for review:** a Calendar read-only on the server counts as read-only for leaving out (`calendar_read_only`), as the user's mark does. Strongest con: ADR 0020 says "marked read-only".
  - **Decision, for review:** `AsksFirst.others` counts the Events the Undo of the rest would change.
  - **Decision, for review:** the fourteen server undo tests were rewritten onto the Snapshot Undo by keeping what they assert and changing how they name the Snapshot (the newest one, or Ctrl+Z and redo); the undo of one Event of a sync is now the Undo limited to its UID.
  - New terms: `UndoReply` (the reply of an Undo: made, or asking first), `UndoAnswer` (the caller's answer to asking first), and the interface types `AsksFirst`, `LeftOutReason`, `Unwritable`, `MoveSideTakenBack`, `LaterChange`; inside the core, `UndoOf` (what an Undo takes back and how) and `EventOf` (a Calendar and UID).
  - Fixed on the way: a move that gave its Event a new UID was reported as a move with its other side removed; `recurrence_scopes.rs`' `an_event_moved_into_a_calendar_with_its_uid_gets_a_new_one` caught it.
  - Conformance Breaches: none.
