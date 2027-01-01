# 193: One sync activity per Calendar; a write answered without an ETag is read back; the server's form of a write is an Incoming Sync change

**What to build:** The last part of the sync from the marks (ADR 0019, "An Outgoing Sync"): a Calendar has one sync activity at a time, and when a server stores another form of an Event than FreeCal sent, that form is taken in as an Incoming Sync Snapshot, like any change on the server; no Entry Version is replaced (decided 2026-12-08, see the comment). Old ticket 154 (`git show design/snapshot-line:.scratch/freecal-v1/issues/154-one-sync-activity-and-read-back.md`) as written, but for that.

- **One sync activity per Calendar:** an Incoming Sync waits for a running Outgoing Sync of the same Calendar, and the other way round, whoever starts it (the Sync Scheduler, "sync now", the sync after adding a Calendar). It is a property of the Sync Engine's entry (`sync_both_ways`, `sync/mod.rs`). 192's closing Database Transaction relies on it: no Incoming Sync moves the server's marks between an Outgoing Sync's requests and its record.
- **An answer with an ETag** means the text was stored unchanged (RFC 4791 §5.3.4): nothing more is done.
- **An answer without an ETag:** the Sender reads the resource back before the closing Database Transaction and stores the ETag it then gets.
- **The read-back is an Incoming Sync change, a Sync Divergence with what was sent as its Base** (ADR 0024), in the closing Database Transaction, not one of its own: first the server's marks move to the sent versions (192), then every Event of the read-back goes through 189's plan and writer, with the versions carrying the server's mark, the sent ones, as `Base`, the user's current versions as Ours and the read-back as Theirs. So only what the server changed in its form, or someone else changed, differs from the Base on the server's side, and a change the user made while the Outgoing Sync ran is the only change on theirs. If it equals what was sent, as Entry Versions, nothing more happens and no Snapshot is made. A form that differs, and Events FreeCal didn't send, make one Incoming Sync Snapshot, with no origin of its own. One Database Transaction, because a stop between two would leave a stored ETag that matches the server beside a server's mark on the sent form, and the server's form wouldn't be fetched again before Mark Reconciliation (ADR 0019, "The invariant").
- **189's plan and writer take the caller's Database Transaction** (the Incoming Sync's own, or this closing one) instead of opening their own; each caller's tests show that its writes are whole.
- **The CalDAV reader drops the `SCHEDULE-STATUS` parameter** (RFC 6638), which the server sets on attendees, so that a write stored as sent reads back as sent (ADR 0017). 175, the reader's ticket, is done, so it is done here.
- **Consequences to test (ADR 0019, "An Outgoing Sync"; ADR 0027, "Consequences"):** a server that only adds what it manages (`DTSTAMP`, `SCHEDULE-STATUS`) makes no Snapshot, and an Undo of the user's change works as without it; where the server's form differs, an Undo of the user's change is blocked (329), which 0.1 accepts (338). **An edit made while the previous one is being sent** needs no rule of its own: the server's answer is compared with what was sent. If the server stored it unchanged, only the user has changed the Event, and the newer edit is sent next. If it rewrote it, both sides changed it and the server's version wins, a Server Event Replacement (189), shown by 332. Google's answer to a write takes the same path (213).
- **Tests** use `RewritingProxy` (`core/tests/support/radicale.rs`): it strips the ETag from the answer to a write, and in a second scenario also changes the stored resource.

Spec: "Sync engine". ADRs 0023 ("Who may write"), 0019 ("An Outgoing Sync"). Layout: "Seams for `/tdd`", 3; "By ticket", 193.

**Blocked by:** 192

**Status:** done

**Effort:** M

**Version:** 0.1

**Switched-off tests:** none. `core/tests/caldav_send.rs`'s `a_write_answered_without_an_etag_*` is on, as it passes after 189 (its review); rewritten here for the read-back.

- [x] An Incoming Sync and an Outgoing Sync of one Calendar never overlap, whoever starts them (test with a held request)
- [x] A write answered without an ETag is read back; the stored ETag is the read-back's
- [x] A read-back equal to what was sent makes no Snapshot, also where the server added `DTSTAMP` or `SCHEDULE-STATUS`
- [x] A server's form that differs arrives as an Incoming Sync Snapshot written in the closing Database Transaction; no Entry Version is replaced or deleted
- [x] After it, the two sides agree and the next Outgoing Sync sends nothing
- [x] An Undo of the user's change after a server's form that differs is blocked and writes nothing; after one that is equal it works
- [x] A change made while the Outgoing Sync ran is compared with the sent version as Base: sent next where the server stored that one unchanged, replaced by the server's form where it rewrote it
- [x] Someone else's change found in the read-back is in the same Incoming Sync Snapshot
- [x] A stop inside the closing Database Transaction leaves nothing of it written, and the next Incoming Sync fetches the resource again
- [x] The test above rewritten; the Store Check passes after every scenario

## Comments

- 2026-12-08 (with the user, from the grilling on repairing broken server shapes, 2026-12-06 to 2026-12-08): the server's form of FreeCal's own write is no longer put in the sent Event Version's place but taken in as an Incoming Sync Snapshot, in the closing Database Transaction. The Calendar History is append-only: the replacing function of `history/` and its allowances in 179's and 188's triggers aren't built, and ADR 0018's one exception is gone. Accepted cons, those for which ADR 0019 had rejected this option: two entries in the Calendar History for one write where the server changes its form, and an Undo that asks first where that change is in the field group the user changed. A change made during the Outgoing Sync is compared with the server's form, no longer sent as made. The readers' dropping what the server manages keeps it rare (here for CalDAV, 210 for Google), as does one text form per `RRULE` (comment on 74). No extra requests: the read-back was already planned. ADRs 0017, 0018 and 0019 updated.
- 2026-12-25: rewritten for the Undo and Divergence decisions (batch D6 of `.scratch/freecal/later/undo-and-conflicts-decisions.md`): the read-back is a Sync Divergence whose Base is what was sent; an Undo over the server's form merges or answers its Divergences (313) in place of asking first. Blocked by 313 for that test.
- 2026-12-31 (session 3 of the 0.1 plan): adapted to ADR 0027 and no longer blocked by 313; the edit made while the previous one is being sent written in as decided with the user.
- 2027-01-01: Started from commit 5ea9357.
- 2027-01-01 (build): Built. A Calendar has one sync activity at a time; a write answered without an ETag is read back in one fetch after the requests, and the closing Database Transaction, once the server's marks are on what was sent, takes it in as an Incoming Sync does.
  - **Decisions, for review**
    1. A sync asked for while one of the same Calendar runs now waits and then runs; until now it was skipped (`start_calendar` gave none). Skipping would keep "never overlap", but a change made during a sync could then wait for the next Poll. Alternative: keep skipping where the running sync is an Incoming Sync. Strongest con: a long First Sync of one Calendar holds up the thread that runs the syncs, so other Accounts' Polls wait too, and pressing "sync now" during a sync costs a second one.
    2. A read-back that fails for a reason about one request is only a Log line: the resource is kept without an ETag, so the Incoming Sync right after fetches it, with what was sent as the base. One that fails about the whole Account is the sync's error. Alternative: every failure is the Calendar's Sync Error. Strongest con: where that Incoming Sync fails too, the Sync Error names its failure, not the read-back's.
    3. All read-backs of an Outgoing Sync are one fetch after its last request, not one after each write, with the Calendar's zone asked for first. Alternative: a `GET` after each write, which needs no zone request. Strongest con: a longer time between write and read-back, in which someone else's change can come in; it is then in the same Incoming Sync Snapshot and wins, as in any Incoming Sync.
    4. `SCHEDULE-STATUS` is dropped from `ATTENDEE` and from `ORGANIZER` (RFC 6638 allows it on both), and by the one iCalendar reader, so from imported files too. Alternative: only when reading from a server. Strongest con: a delivery status in an imported file is lost, though it says nothing outside the server that set it.
    5. Floating times of a fetched resource are read in the Pinned Zone of the version with the server's mark where the current and the sent version have none. Before, an Event deleted or given a zone while its send ran would have read back as changed on the server. Alternative: keep the Unanswered Sends until after the read-back is taken in. Strongest con: an Event the user gave a zone, and the server still has floating, keeps its old Pinned Zone, not the Calendar's present one.
  - **Builds on:** 349, decision 1 (an Incoming Sync goes first where there are Unanswered Sends); 192, decisions 7 and 11.
  - **Near misses:** a Server Object created at an address still kept for another UID isn't recorded as sent (192, decision 11), but its read-back is taken in where it got no ETag; the two sides then agree, and its Unanswered Send stays, without effect, until the next Incoming Sync. A stop test on a Snapshot needs a trigger the test harness keeps its hands off: `arrange_local_store` now leaves a trigger named `stop` alone.
  - **New terms (all code only):** `SyncActivities`, which Calendars have a sync activity now; `SyncActivity`, the one of a Calendar, ended by its drop; `read_back`, the Sender's fetch of what the server took without an ETag; `server_parameter`, a parameter a server manages itself; `calendar_to_sync`, a server Calendar with its address and sync state; `server_pinned_zones` and `SERVER_ENTRY_VERSIONS`, of the versions with the server's mark.
  - **Layout plan:** "Modules" and "By ticket", 193, amended: where the lock is taken, and that the closing Database Transaction runs through the `Recorder`.
  - **Tests:** in `core/tests/server_mark.rs`, one per box, each with the Store Check after it; `a_write_answered_without_an_etag_is_read_back` rewritten. `RewritingProxy` answers each connection on its own thread, so that a held answer doesn't hide a sync that overlaps, and can store another form of a write. The overlap test and the Pinned Zone test were seen to fail without the wait and without decision 5. Switched-off tests: none turned off or on.
  - **Follow-up tickets:** none.
  - Conformance Breaches: none
