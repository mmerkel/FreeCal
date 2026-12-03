# 222: Writes name Events by Combined Event Key

**What to build:** Since 178 an Event Row's ID is its Event Version's row ID and changes with every write (ADR 0018, "Event Versions"), yet the code in `event/` still names the Event a write replaces by that ID, and a write gives back the new one (`JournalTransaction::replace`, from 182 the Snapshot Writer's `put`). An ID held across a write goes stale and fails only when that path runs (`EventNotFound`). ADR 0018 already says every caller names an Event by its Combined Event Key, never by row ID; this ticket makes it so. Decided with the user on 2026-11-29, from the review of 178 (its decision 2).

The situations that use an ID after a write today:

- **S1, the edited Event read back:** an edit gives the window the Event or Occurrence as it is now, by loading the new row ID the step returned (`Core::edit_whole`, `Opened::load_row` in `Core::edit_occurrence`, `core/src/lib.rs`). The key can change in the edit: a move to another Calendar, an arrival under a new UID (`Loaded::write_over`, `event/scope.rs`, ticket 104), "this and following" (a new UID), an Exception whose Occurrence moves (a new recurrence ID).
- **S2, several writes to one UID in one step:** "All occurrences" (`event/scope.rs`, `all`) loads the Recurring Event and its Exceptions once, writes the Recurring Event (its ID goes stale), builds on the new ID (`became`), writes each Exception by the IDs loaded first, and keeps the new ID of the one the user edited (`carry_exceptions`).
- **S3, writes whose new ID is dropped:** Propagate (until 189), cancelling, the old Recurring Event in "this and following".

What to build:

- The Snapshot Writer's `put` and `remove` name the Event Version they replace by its Combined Event Key and find the current one themselves (recurrence IDs compared as text, ADR 0022).
- An edit step gives back the resulting Combined Event Key, and the core reads the edited Event back by it.
- `EventId` stays inside `store/` and `history/`: nothing in `event/`, `sync/` or `lib.rs` names one.

Options weighed (2026-11-29): keys (chosen); IDs guarded by the compiler (a one-use ID, or IDs that die at any write); a run-time check of the ID's age; a handle the write updates in place. Keys alone leave no stale state of either kind, a copied ID or two handles to one row, and match ADR 0018. Strongest con: each write reads its UID's Event Versions first; S2 reads them once per write. If that read ever matters, the in-place handle is the fallback, with the same callers.

Spec: "Calendar History". ADRs 0022, 0018 ("Event Versions"). Layout: "Interfaces designed twice", "The store of Event Versions"; "By phase", 222.

**Blocked by:** 182, 257

**Status:** ready-for-agent

**Effort:** M

- [ ] `SnapshotWriter::put`/`remove` take a Combined Event Key; no `EventId` outside `store/` and `history/` (checked by `grep`)
- [ ] S1: an edit that moves an Event to another Calendar, one arriving under a new UID, "this and following" and an Exception moved to another Occurrence each give back the Event as it is now (tests through the core interface; most exist and pass unchanged)
- [ ] S2: "All occurrences" with Exceptions writes all in one Snapshot and gives back the edited Occurrence (test through the core interface)
- [ ] A write naming a key with no current Event Version fails with `EventNotFound` (test at the Snapshot Writer)

## Comments

- 2026-11-29: From the review of 178, decided with the user. Runs after 182 so that 182 doesn't grow, and before 188 and 189, so that `server_mark` and the Incoming Sync's writer are written against keys from the start. It runs beside 184–187, which take longer, so the longest chain doesn't grow. Strongest con: 184–187 still name Events by row ID where they write, and 222 reworks those writes too.
- 2026-12-03 (with the user): runs after 257. Since 256, recurrence IDs compare as text, so the current Event Version of a key is a lookup in the Local Store (ADR 0022).
