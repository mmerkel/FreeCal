# 11: Backups

**What to build:** FreeCal takes a compressed Backup of each changed Calendar once a day, keeps the last 14, skips Calendars unchanged since their last Backup, and lets the user restore a Calendar from one of its Backups. **Reduced for 0.1** (`release-0.1.md`): one Calendar is restored at a time; several at once are 341.

- **Which Calendars:** Local and CalDAV ones, named by their Provider, so a new Provider has to decide. Not Subscribed Calendars, as their address gives them again (333).
- **What a Backup holds:** the Calendar's Events as the user has them (its current Entry Versions), with their managed fields and Unimplemented Fields, as one compressed `.ics` written by ticket 176's writer, as the export's is (ticket 09). A Backup without the Unimplemented Fields would strip them from the server when it is restored.
- **Changed since the last Backup** (agreed 2026-11-22): an Entry Version of the Calendar began or ended with a Snapshot newer than the newest Snapshot when the last Backup was taken. FreeCal keeps that Snapshot's ID with the Backup and only compares it, so it doesn't matter whether the Snapshot is still kept.
- **Choosing what to restore:** "Restore from Backup…" in a Calendar's menu lists that Calendar's Backups by date, newest first, and its Target Calendar is the Calendar itself. From the app menu, the user first picks among all Calendars with a Backup, those that are gone included; for one that is gone, they choose an existing writable Calendar, with none chosen at first.
- **A restore never creates a Calendar** (ADR 0023, decided 2026-11-21). For a Backup whose Calendar is gone, the user cancels, creates a Calendar and restores again.
- **A restore is one Snapshot** on the user's side, whose recorded origin is the restore of a Backup (ADR 0023; the origin exists since ticket 179). **It replaces the Calendar's content** (ADR 0023, "Restoring a Backup replaces the Calendar's content"): no comparison, no skip, copy or update; after it the Target Calendar holds the Backup's Events and no others, the Events made since the Backup deleted. An Event that reads the same as in the Backup keeps its Entry Version, so only what differs is a change.
- **Reading the Backup** goes through the reader an import uses (tickets 175 and 186), and every field is untrusted. Entries with a prefix the Target Calendar's Provider doesn't hold are dropped, as for an import (ADR 0017).
- **Before it runs,** a warning names how many Events the restore adds, changes and removes, the Events made since the Backup that it deletes included, and for a server Calendar "This changes N Events on the server, for everyone who shares '…'". It runs under the modal "Working…" dialog and sends "Occurrences changed".
- **In a server Calendar** the difference is then sent like any other change (ticket 192). The Mass-Change Guard doesn't count it while the server's side hasn't reached the restore's Snapshot, as the confirmation was the approval (ticket 201). This ticket adds the restore's origin to the ones the guard reads, with a test.
- **Undone like any change:** Ctrl+Z takes the restore back whole, and the Calendar History lists it as a restore (207; whichever of the two is built second adds the line).
- **Read-only Calendars** can't be Target Calendars, as for an import.

Spec: US-88, US-89, US-90; "Backups"; "Calendar History"; "Untrusted content". ADRs 0017, 0023, 0019 (the Mass-Change Guard).

**Blocked by:** 03, 176, 182, 186, 201

**Status:** ready-for-agent

**Effort:** M

**Version:** 0.1

- [ ] A daily compressed `.ics` Backup per changed Calendar in the data directory, including Local Calendars, with the Unimplemented Fields (tested with the controllable clock)
- [ ] Unchanged Calendars are skipped
- [ ] Only the last 14 Backups per Calendar are kept
- [ ] The restore dialog lists a Calendar's Backups by date; from the app menu it offers every Calendar with a Backup, gone ones included, whose Backup goes into an existing writable Calendar the user chooses
- [ ] Read-only Calendars aren't offered as Target Calendar, nor "Restore from Backup…" in their menu; no Calendar is created
- [ ] No Backup is taken of a Subscribed Calendar, once there are any (333 tests it)
- [ ] A restore past the Mass-Change Guard's thresholds is sent without a pause, its Undo is paused
- [ ] The restore runs after a warning with the numbers, the deletions of Events made since and the server line, under the modal "Working…" dialog, and sends "Occurrences changed"
- [ ] A restore is one Snapshot with the restore as its origin; Ctrl+Z takes it back whole; an Event the Backup holds unchanged keeps its Entry Version
- [ ] The hostile test Event survives a Backup and its restore unchanged, with no property injected

## Comments
- 2026-11-16: Reworded from the triage against ADRs 0017 to 0020: a restore is one Snapshot, and a Calendar with a Conflict can be restored. Blocked by 147 as agreed in the triage. Added while rewording, for review: blocked by 144 and 149 too, since a Backup is written by the writer and must hold the Unimplemented Fields; "changed" is read from the User's Pointer; no restore into a Read-only Calendar; the confirmation with its numbers, which ticket 22 names as the approval.
- 2026-11-21: Decided in a grilling: a restore chooses Backups by date, each with a Target Calendar (its own Calendar, else one of the same name, else none; one Backup per Calendar), and never creates a Calendar, so a Backup of a Calendar that is gone is restored into one the user creates first. Several Calendars restore as one Snapshot. Blocked by 71 too, for the list with Target Calendar selects. Effort left at M, for review: the multi-Calendar dialog adds to it.
- 2026-11-21: Decided in a grilling: a restore replaces Events with guests like any other, although the user can't edit them, until the attendee features (ticket 126). Its confirmation counts them with the rest.
- 2026-11-22: Reworded from the grilling on critique 2 (ADRs 0018 to 0020 rewritten): no User's Pointer; "changed since" compares Snapshot IDs on the one line.
- 2026-11-22: Agreed by the user: "changed since the last Backup" compares Snapshot IDs on the one line.
- 2026-11-28: References in the body renumbered for the redesign (new tickets 173 to 214). Comments above this one cite the old numbers; `redesign-plan.md`, "Old tickets in scope", maps them.
- 2026-11-30 (from ticket 179): the Snapshot's origin has no restore yet: this ticket adds `TransactionOrigin`'s restore (or its successor's) and `restore` to `snapshot.origin`'s `CHECK` (`core/src/store/schema.rs`).
- 2026-12-25, rewritten for the Undo and Divergence decisions (batch D7 of `.scratch/freecal/later/undo-and-conflicts-decisions.md`): a Backup restore replaces the Calendar's content, the whole-Calendar form of Restore Version, with no skip, copy or update; its warning counts the deletions of Events made since and names the server; a restore that changes an Event in Conflict ends the Conflict (191).
- 2026-12-31 (session 3 of the 0.1 plan): reduced to one Calendar at a time, without 71's list and without Conflicts; several at once are 341. Blocked by 201, which is built first, so that the guard's case is tested here. Inferred, for review: a gone Calendar's Backup proposes no Target Calendar, not even one of the same name, since its content would be replaced. Strongest con: one more click in the case that is usually meant.
- 2027-01-01 (from ticket 201): the Mass-Change Guard leaves out what a Snapshot of origin import changed or deleted. This ticket adds the restore's origin there: `server_changes` (`core/src/history/unsent.rs`) passes the one approved origin to its query (`core/src/store/sql/mod.rs`), which has to take both. Its tests go beside those in `core/tests/mass_change_guard.rs`.
- 2027-01-01 (from ticket 201, opened again; replaces the comment above): what an import deleted counts, what a restore deleted doesn't. `changes_to_server` (`core/src/history/unsent.rs`, formerly `server_changes`) passes the import's origin to its query in `core/src/store/sql/mod.rs`, which reads it only for an Event Entry with a current Entry Version, from the Snapshot that began it. This ticket adds the restore's origin there, and for a deleted Event Entry the origin of the Snapshot its last Version Span ended with, for the restore's alone (the join is in the query at commit 908aeed). Its tests go beside those in `core/tests/mass_change_guard.rs`.
