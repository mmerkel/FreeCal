# 192: An Outgoing Sync sends what differs between the Current-Version Marks; `unsent_change` goes

**What to build:** What to send is derived, not recorded (ADR 0019): the Events whose current Entry Version differs from the one with the server's mark, or exists on one side only. An Outgoing Sync records its outcome in one closing Database Transaction. The list of Unsent Changes and the Sent Event Rows come out, with the glue of 182, 188 and 189. Old ticket 153 (`git show design/snapshot-line:.scratch/freecal-v1/issues/153-outgoing-sync-from-the-marks.md`) as written.

- **What to send:** read at the start of the Outgoing Sync by a reader in `history/`, with the Entry Versions current then, which are "what was sent". Versions on both sides are an update, on the user's side only a create, on the server's side only a delete. On CalDAV the Sender sends per Calendar and UID, one resource for all that differs in it. Whether it may send: the rules the Sync Engine has today for a Server read-only Calendar (`sync::sync_calendar`).
- **The requests** run outside any Database Transaction. Every update and delete is conditional on the stored ETag.
- **The closing Database Transaction,** one per Outgoing Sync: stores the new ETags and moves the server's mark of each Event sent to the version that was sent; leaves what wasn't sent as it is, still different and sent next time. No Snapshot is made.
- **A change the user makes while an Outgoing Sync runs** ends the sent version and is simply still different afterwards; no Sent Event Rows are needed.
- **FreeCal stopped in the middle:** nothing was recorded; the next Incoming Sync finds changed ETags and fetches, and until then the Events show as not sent.
- **An Unsent Change, as the user sees it,** is such a difference. Everything that reads the list today reads the marks instead (`store/sql/mod.rs`'s readers rewritten): the Unsent Mark's data on an Event and an Occurrence, the warning when quitting, the Sync Engine's check for a Server read-only Calendar with changes to send. "Since when" is the time of the Snapshot with which the user's Entry Version began. The core interface reads as before.
- **Why a send failed** (ticket 124, shown in the Event's details), kept today on the Unsent Change, moves to a table of its own by Calendar and UID, named after its existing type, written in the closing Database Transaction and removed when the UID no longer differs. Chosen here, not in an ADR: the reason is the one thing about an unsent change that can't be derived.
- **What comes out:** `unsent_change` and its indexes; the `SnapshotWriter`'s recording of Unsent Changes and the Sender's hooks (182), the move of the marks per sent UID (188), the setting after an Incoming Sync (189); the Sent Event Rows.

Spec: US-62, US-63, US-72, US-131; "Sync engine"; "Local Store". ADR 0019 ("What to send", "An Outgoing Sync"). Layout: "Tables (end state)" (the Current-Version Marks); "By ticket", 192.

**Blocked by:** 189

**Status:** done

**Effort:** M

**Version:** 0.1

**Switched-off tests:** none. The ETag group of `core/tests/caldav_send.rs` (`an_edit_is_not_written_over_a_newer_*`, `an_update…`, `a_delete_without_a_stored_etag_waits`, `a_write_answered_without_an_etag_*`) is on, as it passes after 189 (its review), and stays green here; rewritten only where what it arranges is gone. **Rewritten:** `core/tests/offline_editing.rs`; the tests in `sync/caldav/sender.rs` on resource naming and refusals. **Deleted tests:** the Unsent Changes and Sent Event Rows group of `caldav_send.rs`; the stored send-failure tests of `sender.rs`.

- [x] The Sender reads what to send from the two marks; `unsent_change` and the Sent Event Rows are gone from the code and the schema
- [x] One closing Database Transaction per Outgoing Sync records the ETags and the server's marks of what was sent
- [x] After a full send the server's marks are on the versions that were sent, an Undo's too, and nothing differs; after a partial send (one UID refused) they moved for what was sent only
- [x] A change made while the requests run is sent by the next Outgoing Sync (test with a held request)
- [x] An edit and its Undo before any sync send nothing; an edit and an edit back by hand to the server's content send nothing and show no Unsent Mark
- [x] A stop between the requests and the closing Database Transaction is repaired by the next Incoming Sync
- [x] The Unsent Mark's data, the quit warning and the reason a send failed read as before through the core interface; `src/App.quit.test.ts` passes unchanged
- [x] The tests above green, rewritten or deleted; the Store Check passes after every scenario
- [x] `GLOSSARY.md` follows: Unsent Change, Outgoing Sync, Sender, Combined Event Key, Read-only Calendar and User's Version where they speak of a kept list; Sent Event Rows goes
- [x] An Exception deleted and another made on its Occurrence before the sync are sent as one replacement; the server's mark then is on the second and no longer on the first

## Comments
- 2026-12-15 (with the user, from the discussion of 277): see ADR 0019, "Which Event Entry an incoming Exception is". A change of a recurrence ID's form shows between the marks, as it is a new Entry Version (277).
- 2027-01-01: Started from commit ddfcba2.
- 2027-01-01 (build): Built. What to send is what differs between the two Current-Version Marks, compared by content; no list of Unsent Changes is kept. An Outgoing Sync reads it once, sends, and records all outcomes in one closing Database Transaction. Why a send failed is in `send_failure`, by Calendar and UID.
  - **Decisions, for review** (the user was away):
    1. "Differs" is defined once, as a view in the schema (`differing_event_entry`), which the readers and the Store Check ask. Alternative: an SQL fragment in `store/sql/mod.rs`. Strongest con: changing the definition after the first release is a migration.
    2. The view compares content column by column, in the form stored. Alternative: compare in Rust, in the canonical form. Strongest con: a column added to `entry_version` must be added to the view too; a test fails if it isn't.
    3. A Send Failure whose UID no longer differs is removed at the end of every Snapshot, across all Calendars. Alternative: only for the UIDs the Snapshot wrote. Strongest con: every edit checks every kept Send Failure (few rows, through indexes).
    4. A send that succeeds also removes the UID's Send Failure where the user changed the Event meanwhile, so that it still differs. The ticket names only "no longer differs". Alternative: keep it until nothing differs. Strongest con: one more rule than the ticket has.
    5. Where the current version's Version Span has no beginning (ticket 185's drop, not built), "since when" is the time of the oldest kept Snapshot. Alternative: an optional time in the core interface. Strongest con: the time shown would be too late.
    6. UIDs are sent in the order of their first differing Event Entry, where the list was in the order of the changes. Alternative: by the time of the change. Strongest con: after an account-wide stop, an older Event's new change goes before an older change of a newer Event.
    7. The closing Database Transaction also runs when the Outgoing Sync stopped early, as on a lost connection, for what was sent before. Alternative: record nothing and leave it to the next Incoming Sync. Strongest con: none of weight; the ticket's "one per Outgoing Sync" holds.
    8. An Exception deleted and made again with the same content still differs, as the two are two Event Entries, and is sent once. Alternative: compare across Event Entries of one Occurrence. Strongest con: one unneeded send.
    9. `a_stored_send_failure_is_read_back_untrusted` is kept, moved to `sync/mod.rs`, though the ticket lists the stored send-failure tests as deleted, since the code it tests stays. Strongest con: it departs from the ticket's list.
  - **Given by the ticket, but seen by the user:** "since when" is now the latest change, not the first one unsent. So each further edit of an unsent Event also restarts the 5 seconds before its dashed outline (`OUTLINE_DELAY_MS`, `src/lib/unsent.ts`), except while its Account is Offline.
  - **Builds on:** 188 decision 1 (a UID has a Server Object exactly when it has a server's mark). 189's decisions 5 and 6 are gone with the reset of the Unsent Changes.
  - **Near misses:** none of the decisions stops the run. Seen on the way, not changed: (a) a create whose address another Server Object is already kept at fails the closing Database Transaction for every UID of that Outgoing Sync, not for its own alone; as after a stop, the next Incoming Sync repairs the marks. Not tested. (b) As before, a change made between the check for Unsent Changes (`Core`, `core/src/lib.rs`) and the Sender's read is sent without a Signal of its own.
  - **Cost:** every lookup by UID uses an index; the count in the Sync Status reads every Event Entry of each server Calendar, where the list read only the Unsent Changes. Not measured.
  - **188's gap stays:** if a bug ever set the server's mark on a version never sent, the change would be neither sent nor shown, and no check finds it.
  - **Layout plan, changed:** the view; when a Send Failure goes (decision 4); the count in the Sync Status is read in `store/sql/mod.rs`, from the same view.
  - **New terms** (code only): `differing_event_entry`, `differing_event_entries`, `has_unsent_changes`, `uids_to_send`, `UnsentChanges`, `delete_settled_send_failures`, `delete_send_failure`, `Tried`, the table and reader `send_failure`, and the Store Check's `send_failure_is_of_what_differs`, which replaces `what_differs_is_unsent`.
  - **Tests:** the boxes' scenarios are in `core/tests/server_mark.rs`, against Radicale. The stop before the closing Database Transaction is arranged by putting the Local Store's marks, ETags and sync token back after a send, not by stopping FreeCal. The partial send's UID isn't sent for lack of an ETag; a refused write is in `caldav_send.rs` and the Sender's unit tests. Switched off: none.
  - **ADR 0023** lists the new Store Check query instead of the old one. ADRs 0011 to 0015 still name `unsent_change`; they are superseded and left.
  - Follow-up tickets: none; a comment on 185 for decision 5.
  - Conformance Breaches: none added; narrowed, number 3 ("The Local Store doesn't enforce that its fields read"): its last loose table is gone.
