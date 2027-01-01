# 314: Restore Version and Revert Change

**What to build:** From the Undo and Divergence decisions (2026-12-23, `.scratch/freecal/later/undo-and-conflicts-decisions.md`), after 313. The History windows make actions of the user, not Undos, so Ctrl+Z takes them back like an edit (ADR 0020, "Only Ctrl+Z makes Undos; the History windows make actions of the user").

- **Restore Version** (`user_action` `restored_version`, origin `user`): an Event's whole state at one point of its History comes back, every Event Entry (series and Exceptions) in its current Calendar. No comparison, no question: Exceptions created since end, an Event deleted since comes back, one moved since is restored where it is now. Not offered in a Read-only Calendar. It serves the Conflict's "All yours" (191), "Restore my version" after a Server Event Replacement (205) and the merge toast's button (206).
- **The warning for a Recurring Event:** the core answers the counts the confirmation names (the Exceptions created or changed since that are lost); the window words it.
- **Revert Change** (`user_action` `reverted_change`, origin `user`, no `undoes`): takes back what one Snapshot changed and keeps what came after, an Incoming Sync Snapshot included: the Undo's computation (313), always answering with its Divergences (311), even with nothing changed since, with the count for "This changes N Events on the server, for everyone who shares '…'". Ctrl+Z reaching a Snapshot already reverted finds it as before and writes an empty Undo (312).
- The merge is automatic, always (ADR 0024); switching it off is ticket 328, which may assume nothing here beyond the comparison's rows.

Spec: US-148, US-155; "Calendar History". ADRs 0019 ("How a Conflict ends"), 0020, 0023, 0024. Layout: "By phase", 314.

**Blocked by:** 313

**Status:** ready-for-agent

**Effort:** M

**Version:** 0.3

- [ ] Restore Version of a single Event and of a Recurring Event with Exceptions created, changed and deleted since, and of an Event deleted or moved since; refused in a Read-only Calendar (tests through the core interface)
- [ ] The counts for the Recurring Event's warning
- [ ] Revert Change of a user's Snapshot and of an Incoming Sync Snapshot, with later changes kept; it always answers the Divergences with the server count, and writes only through the second call
- [ ] Both kinds recorded, and taken back by Ctrl+Z; Ctrl+Z after a Revert Change of the same Snapshot writes an empty Undo
- [ ] The types regenerated and the fake core

## Comments

- 2026-12-31 (session 3 of the 0.1 plan): Not in 0.1 (`release-0.1.md`). Tests the Mass-Change Guard's cases left out of 201: a Revert Change of an Incoming Sync Snapshot past the thresholds is paused, and so are Restore Versions past them made one by one. The Undo's computation it reuses is 313's, as 0.1's Undo compares nothing (329). The window's part is 340.
- 2027-01-01 (from 186): test here that a Revert Change of an Incoming Sync Snapshot that changed an alarm alone brings the Unimplemented Fields back; 0.1 has no way to take back such a Snapshot.
