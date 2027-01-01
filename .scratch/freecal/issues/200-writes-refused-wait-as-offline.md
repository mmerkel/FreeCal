# 200: Writes refused: changes wait as when offline, and the read-only mark is the user's decision and leaves nothing waiting

**What to build:** A server that refuses changes is treated like being offline in one direction (ADR 0019, "When the server refuses changes"); only the user's read-only mark makes a Read-only Calendar. The core part of old ticket 166 (`git show design/snapshot-line:.scratch/freecal-v1/issues/166-writes-refused-waits-like-offline.md`); the window's bar, confirmation and error message are 203's.

- **Editable while writes are refused:** a Calendar the server reports read-only but that isn't marked stays editable. A refused write leaves what differs as it is (192's closing Database Transaction records nothing for it) and gives the Calendar the Sync Error "writes refused", a kind of its own in `sync_status.rs`. Undo, redo and resolving Conflicts work as in any writable Calendar. The core's refusal of changes (`CalendarReadOnly`, ticket 131's module `read_only.rs`) follows the mark alone: `server_read_only` no longer counts there.
- **Every Poll reads privileges** (`server_read_only`, `remote.rs`) while writes are refused and the Calendar isn't marked; once the server allows changes again, the waiting changes are sent and the Sync Error goes. Other Calendars keep the spec's occasions ("Writability").
- **The mark when added:** set only if the server doesn't allow changes (US-18 is dropped; remove any pre-1.0 default left in the code).
- **Removing the mark asks the server:** the call first reads the server's privileges (`current-user-privilege-set` for CalDAV) and fails with an error of its own when the server can't be reached or says no; a server that says nothing counts as allowing changes. Local Calendars are exempt.
- **A Calendar with the read-only mark has no Unsent Change and no open Conflict** (ADR 0019, "When the server refuses changes", adjusted 2026-12-25). Setting the mark is one call, from the Calendar's menu and from 203's "Stop waiting and mark read-only" alike, in one Database Transaction:
  - **It drops the Unsent Changes:** where any UID differs from the version with the server's mark, one Snapshot of a new origin, mark read-only (`mark_read_only`, `snapshot.origin`), puts the versions with the server's mark in place of the user's. It is one of the user's own Snapshots, so once the mark is removed Ctrl+Z takes it back and brings the waiting changes back (180).
  - **It ends every open Conflict of the Calendar** (ADR 0019, "How a Conflict ends"): `resolved_at` on each, with the server's version, already current, staying, as a Read-only Calendar offers no choice of the user's. "Conflicts changed" names them. Ctrl+Z of the Snapshot leaves them ended, as nothing reopens a Conflict (191).
  - **It sets the mark.** Where nothing differs and no Conflict is open, that is all: no Snapshot.
  - **The counts first:** the core gives the number of Events waiting in a Calendar and of its open Conflicts, for 203's confirmation, which is asked only where either isn't zero.
  - **An Outgoing Sync running** for the Calendar: the call waits for its closing Database Transaction, as one sync activity runs per Calendar, so what the server accepted meanwhile is no longer unsent and isn't dropped (approved by the user, 2026-12-25).
- **Afterwards nothing can wait there:** the core refuses every change of the user's in a marked Calendar (131's module), an Undo, a redo and a Revert Change leave it out (180), and an Incoming Sync finds no Unsent Change to clash with, so no Conflict opens. The Store Check gains both invariants: no Event of a marked Calendar differs from the version with the server's mark, and no Conflict of one is open.
- **Types:** the new Sync Error kind, the calls and the error are interface types; regenerate the TypeScript types. The window's part stays what the type change forces (a plain fallback text); 203 writes the bar and the words.

Spec: US-16, US-17, US-19, US-154; "Writability"; "Calendar History". ADRs 0019 ("When the server refuses changes", "How a Conflict ends"), 0020 ("Read-only Calendars"). Layout: "Tables (end state)" (`snapshot.origin`, `calendar`'s "writes refused" state); "Seams for `/tdd`", 3; "By phase", P4, 200.

**Blocked by:** 180, 190, 192

**Status:** ready-for-agent

**Effort:** M

**Version:** unassigned

**Rewritten:** `core/tests/caldav_sync.rs`'s read-only and permission group; `caldav_send.rs`'s `a_write_the_server_refuses_is_a_sync_error_of_the_calendar`; `caldav.rs`'s `a_write_refused_for_its_content_is_no_refusal_of_writes`. The privilege read once when adding survives.

- [ ] A Calendar whose writes are refused but that isn't marked stays editable, and its changes wait under "writes refused"
- [ ] A Calendar is marked when added only if its server doesn't allow changes
- [ ] Removing the mark asks the server first and fails with an error when it can't be reached or says no; a Local Calendar's mark is removed without asking
- [ ] Every Poll reads privileges while writes are refused without the mark, and sends once they are back
- [ ] Setting the mark where changes wait is one Snapshot of origin `mark_read_only` with the mark, in one Database Transaction; Ctrl+Z takes it back once the mark is gone; where nothing waits, no Snapshot is written
- [ ] The core counts a Calendar's waiting Events and its open Conflicts
- [ ] Setting the mark ends every open Conflict of the Calendar in its Database Transaction, and Ctrl+Z of its Snapshot leaves them ended
- [ ] Setting the mark while an Outgoing Sync of the Calendar runs waits for its closing Database Transaction; a change the server accepted meanwhile isn't dropped
- [ ] The Store Check's two queries (a marked Calendar has no Unsent Change and no open Conflict), each with a test that breaks it by hand
- [ ] Tests through the core interface against Radicale with a user whose rights change, test-first: a refused write leaves the Calendar editable and the change waiting; an edit made while writes are refused waits too; a Poll that finds the rights back sends the waiting changes; removing the mark fails while the server says no and works once it allows; setting the mark from the menu and through "Stop waiting and mark read-only" drops the waiting changes and ends the open Conflicts; after it and removing the mark, Ctrl+Z brings the dropped changes back; a Calendar added without rights is marked, one with rights isn't
- [ ] The tests above rewritten; the Store Check passes after every scenario

## Comments

- 2026-12-02 (from the discussion of 181's decisions): 181's Undo leaves out an Event, and Ctrl+Z and redo pass over a Snapshot, by the same `ReadOnly::calendar_read_only` (`core/src/read_only.rs`) that refuses edits; it is called in `Plan::make` (`core/src/history/undo.rs`). Making it follow the mark alone covers the Undo too. The test of "Undo, redo … work as in any writable Calendar" should include an Undo that would have asked first, as 181's did for a Calendar refusing writes.
- 2026-12-25: rewritten for the Undo and Divergence decisions (batch D6 of `.scratch/freecal/later/undo-and-conflicts-decisions.md`): setting the mark through "Stop waiting" ends every open Conflict of the Calendar, counted in the confirmation. Blocked by 190. The comment above names 181's Undo that asks first; since 313 an Undo answers its Divergences instead, tested the same way. Corrected the same day with the user: "Stop waiting" without setting the mark is only for a Calendar already marked, so both forms end the Conflicts. Changed again the same day with the user: a Calendar with the read-only mark has no Unsent Change and no open Conflict, so setting the mark, from anywhere, drops the one and ends the other, and "Stop waiting" on a Calendar already marked goes; the old rule that the mark only stops new changes (130) is reversed. Approved by the user the same day: waiting for a running Outgoing Sync; the origin renamed from "stop waiting" to `mark_read_only`, a name for the code only, as the menu makes it too.
- 2026-12-31 (session 3 of the 0.1 plan): Not in 0.1 (`release-0.1.md`): a Calendar whose server says it can't be written to is read-only in FreeCal, as built today. The window's part is now 339, no longer 203.
- 2027-01-01, the user, from the discussion of 349: setting the read-only mark also removes the Calendar's Unconfirmed Sent Changes (349's record of what was sent without an answer that tells), in the same Database Transaction, and its confirmation counts a change taken back that the server may still hold, by the rule in 18. Otherwise the next Incoming Sync could take the sent version as the base and leave an Unsent Change in a Read-only Calendar.
