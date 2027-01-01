# 201: The Mass-Change Guard checks every Outgoing Sync

**What to build:** Before an Outgoing Sync sends, the core counts what it would change or delete on the server; past the thresholds it sends nothing and the Calendar is Paused, a Sync Status of its own with the numbers, which the user ends with "Send" or by undoing (ADR 0019, spec "Sync engine"). As what to send is derived since 192, this is what stands between a fault in deriving it and the server. Incoming Syncs aren't checked. The core part of old ticket 22 (`git show design/snapshot-line:.scratch/freecal-v1/issues/22-mass-change-guard.md`); the window's "Send" is 203's, built together with this ticket.

- **Where:** in the Sender (`sync/caldav/sender.rs`), after it has read what differs between the Current-Version Marks and before the first request.
- **What counts:** the Event Entries, a Recurring Event and each of its Exceptions as one each, on both sides of the share (decided 2027-01-01), that it would change or delete on the server: those with a version carrying the server's mark whose current user's version differs or is missing. Creations don't count. The share is of the Events on the server's side. The thresholds are `mass_change_guard::exceeded` as it is (more than 10 Events **and** more than 5%).
- **Not counted:** an Event whose current version began with a Snapshot of origin import or Backup restore (read from `history/`) and doesn't carry the server's mark: the import's choice or the restore's confirmation was the approval. A Backup restore replaces the Calendar's content (ADR 0023, "Restoring a Backup replaces the Calendar's content"), so it also deletes the Events made since the Backup; its warning counts those, so an Event such a Snapshot deleted isn't counted either. The one place where sync reads origins. The restore's case is tested once ticket 11 makes restores.
- **Everything else counts:** an Undo or redo (of an import or a Backup restore too), many small edits made offline or while writes were refused. A Server Event Replacement leaves nothing that differs, so it never counts. Not in 0.1, and tested by the tickets that build them: Restore Version and Revert Change as actions of the user (314), also where they take back a Server Event Merge or Replacement (the merge toast's button, 198; a Conflict's "All yours", 191), a Revert Change of an Incoming Sync Snapshot, a choice saved in a Conflict's Field Group Comparison (191), a Server Event Merge's combination.
- **Paused:** past the thresholds nothing is sent, and the Calendar's Sync Status is Paused, a state of its own beside Sync Error, with the numbers to change and delete as values. The overall status has Paused too, after Sync Error and before Offline. The window learns that a Calendar is paused, and the numbers, also while it syncs, so that the pause mark (203) doesn't go at every Poll. A paused Calendar takes in Incoming Syncs and stays editable; every later Outgoing Sync is checked afresh: once under the thresholds it sends and the pause ends, while past them the numbers are brought up to date. An Event's reason for being unsent says its Calendar is paused.
- **"Send":** a call on the core interface for one Calendar that runs one Outgoing Sync without the check, sending what differs at that moment. Nothing stores the approval; the next Outgoing Sync is checked again. Refused when the Calendar isn't paused.
- **Types:** the Sync Status and overall state Paused, the unsent reason and the call are interface types; regenerate the TypeScript types. The window's part stays what the type change forces; 203 adds "Send" and the words.

Spec: US-98; the Mass-Change Guard under "Sync engine"; "Backups"; "Signals"; "Core application interface". ADRs 0023 (a Snapshot's origin, "Restoring a Backup replaces the Calendar's content"), 0019 ("The Mass-Change Guard", "Consequences"). Layout: "By ticket", 201.

**Blocked by:** 192

**Status:** ready-for-agent

**Effort:** M

**Version:** 0.1

- [ ] Every Outgoing Sync is checked before its first request; Incoming Syncs aren't
- [ ] Changes and deletes on the server count; creations don't; an Event last changed by an import the server's side hasn't reached doesn't, nor one a Backup restore changed or deleted (once 11 makes restores)
- [ ] Past the thresholds nothing is sent and the Calendar's Sync Status is Paused, with the numbers; the overall status is Paused unless there is a Sync Error; an unsent Event's reason says paused
- [ ] A paused Calendar takes in Incoming Syncs and is sent again by itself once under the thresholds
- [ ] "Send" runs one Outgoing Sync unchecked, stores nothing, and is refused on a Calendar that isn't paused
- [ ] Tests through the core interface against Radicale, test-first: the exact boundaries of both thresholds; changes and deletes counted, creations not; an import past the thresholds sent without a pause; its Undo paused; a redo of that Undo paused; an import the server's side has reached, then edited, counts; "Send" sends and the next Outgoing Sync is checked again; a pause ended because the user undid enough; an Incoming Sync taken in while paused; a large Incoming Sync not checked; a Server Event Replacement isn't counted (old 152's test, moved here)

## Comments

- 2026-12-25: rewritten for the Undo and Divergence decisions (batch D6 of `.scratch/freecal/later/undo-and-conflicts-decisions.md`): the Undo of an Incoming Sync Snapshot limited to one Event is gone, and Restore Version and Revert Change count in its place; a Backup restore replaces, so its deletions of the Events made since the Backup aren't counted, like its changes (inferred from ADR 0023's warning naming them; approved by the user, 2026-12-25).
- 2026-12-31 (session 3 of the 0.1 plan): the cases of tickets not in 0.1 (314, 191, 198) are left to them; the restore's case is tested by 11, which is built after this.
- 2027-01-01, the user, before the run of part B, 192 to 18: each Event Entry counts, so a Recurring Event with 11 Exceptions counts as 12, as Unsent Changes are counted. Alternative: one per Recurring Event with its Exceptions. Strongest con, accepted: deleting one such Recurring Event can pause a small Calendar. Both thresholds are "more than", as `exceeded` has them: exactly 10, or exactly 5%, doesn't pause.
- 2027-01-01, the user: Paused is a Sync Status of its own, not a kind of Sync Error, as nothing failed. The overall status is the first that applies of Conflict (not in 0.1), Sync Error, Paused, Offline, Syncing, Synced. Alternative: a kind of Sync Error shown differently, an exception in the sidebar, the status indicator, the tray and 202. `GLOSSARY.md`, ADR 0019 and the spec are amended.
