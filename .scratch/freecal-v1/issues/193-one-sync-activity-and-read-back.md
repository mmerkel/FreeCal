# 193: One sync activity per Calendar; a write answered without an ETag is read back; the server's form of a write is an Incoming Sync change

**What to build:** The last part of the sync from the marks (ADR 0019, "An Outgoing Sync"): a Calendar has one sync activity at a time, and when a server stores another form of an Event than FreeCal sent, that form is taken in as an Incoming Sync Snapshot, like any change on the server; no Entry Version is replaced (decided 2026-12-08, see the comment). Old ticket 154 (`git show design/snapshot-line:.scratch/freecal-v1/issues/154-one-sync-activity-and-read-back.md`) as written, but for that.

- **One sync activity per Calendar:** an Incoming Sync waits for a running Outgoing Sync of the same Calendar, and the other way round, whoever starts it (the Sync Scheduler, "sync now", the sync after adding a Calendar). It is a property of the Sync Engine's entry (`sync_both_ways`, `sync/mod.rs`). 192's closing Database Transaction relies on it: no Incoming Sync moves the server's marks between an Outgoing Sync's requests and its record.
- **An answer with an ETag** means the text was stored unchanged (RFC 4791 §5.3.4): nothing more is done.
- **An answer without an ETag:** the Sender reads the resource back before the closing Database Transaction and stores the ETag it then gets.
- **The read-back is an Incoming Sync change, a Sync Divergence with what was sent as its Base** (ADR 0024), in the closing Database Transaction, not one of its own: first the server's marks move to the sent versions (192), then every Event of the read-back goes through 189's plan and writer, with the versions carrying the server's mark, the sent ones, as `Base`, the user's current versions as Ours and the read-back as Theirs. So only what the server changed in its form, or someone else changed, differs from the Base on the server's side, and a change the user made while the Outgoing Sync ran is the only change on theirs. If it equals what was sent, as Entry Versions, nothing more happens and no Snapshot is made. A form that differs, and Events FreeCal didn't send, make one Incoming Sync Snapshot, with no origin of its own. One Database Transaction, because a stop between two would leave a stored ETag that matches the server beside a server's mark on the sent form, and the server's form wouldn't be fetched again before Mark Reconciliation (ADR 0019, "The invariant").
- **189's plan and writer take the caller's Database Transaction** (the Incoming Sync's own, or this closing one) instead of opening their own; each caller's tests show that its writes are whole.
- **The CalDAV reader drops the `SCHEDULE-STATUS` parameter** (RFC 6638), which the server sets on attendees, so that a write stored as sent reads back as sent (ADR 0017). 175, the reader's ticket, is done, so it is done here.
- **Consequences to test (ADR 0019, "An Outgoing Sync"; ADR 0020, "An Undo or redo merges where nothing clashes, and asks where something does"):** a server that only adds what it manages (`DTSTAMP`, `SCHEDULE-STATUS`) makes no Snapshot, and an Undo of the user's change works as without it; where the server's form differs in another Field Group than the user changed, an Undo of the user's change merges: it takes the change back and keeps the server's form; in the same Field Group, the Undo is a Clash and answers its Divergences (313) before anything is written; a change the user made while the Outgoing Sync ran is merged with the server's form (ADR 0024): a Server Event Merge where no Field Group changed on both sides, a Conflict on a Clash (until 198 merges, a Server Event Replacement in both cases, 189). Google's answer to a write takes the same path (213).
- **Tests** use `RewritingProxy` (`core/tests/support/radicale.rs`): it strips the ETag from the answer to a write, and in a second scenario also changes the stored resource.

Spec: "Sync engine". ADRs 0023 ("Who may write"), 0019 ("An Outgoing Sync"). Layout: "Seams for `/tdd`", 3; "By phase", P3, 193.

**Blocked by:** 192, 313

**Status:** ready-for-agent

**Effort:** M

**Switched-off tests:** turns on and rewrites `core/tests/caldav_send.rs`'s `a_write_answered_without_an_etag_*`, switched off by 189 with "until ticket 193".

- [ ] An Incoming Sync and an Outgoing Sync of one Calendar never overlap, whoever starts them (test with a held request)
- [ ] A write answered without an ETag is read back; the stored ETag is the read-back's
- [ ] A read-back equal to what was sent makes no Snapshot, also where the server added `DTSTAMP` or `SCHEDULE-STATUS`
- [ ] A server's form that differs arrives as an Incoming Sync Snapshot written in the closing Database Transaction; no Entry Version is replaced or deleted
- [ ] After it, the two sides agree and the next Outgoing Sync sends nothing
- [ ] An Undo of the user's change after it merges where the server changed another Field Group, and answers its Divergences, writing nothing, where it changed the same one
- [ ] A change made while the Outgoing Sync ran is compared with the sent version as Base: replaced by the server's form now, a Server Event Merge or a Conflict once 198 and 190 are there (the tests written so that 198 turns the merge case on)
- [ ] Someone else's change found in the read-back is in the same Incoming Sync Snapshot
- [ ] A stop inside the closing Database Transaction leaves nothing of it written, and the next Incoming Sync fetches the resource again
- [ ] The test above on again; the Store Check passes after every scenario

## Comments

- 2026-12-08 (with the user, from the grilling on repairing broken server shapes, 2026-12-06 to 2026-12-08): the server's form of FreeCal's own write is no longer put in the sent Event Version's place but taken in as an Incoming Sync Snapshot, in the closing Database Transaction. The Calendar History is append-only: the replacing function of `history/` and its allowances in 179's and 188's triggers aren't built, and ADR 0018's one exception is gone. Accepted cons, those for which ADR 0019 had rejected this option: two entries in the Calendar History for one write where the server changes its form, and an Undo that asks first where that change is in the field group the user changed. A change made during the Outgoing Sync is compared with the server's form, no longer sent as made. The readers' dropping what the server manages keeps it rare (here for CalDAV, 210 for Google), as does one text form per `RRULE` (comment on 74). No extra requests: the read-back was already planned. ADRs 0017, 0018 and 0019 updated.
- 2026-12-25: rewritten for the Undo and Divergence decisions (batch D6 of `.scratch/freecal-v1/undo-and-conflicts-decisions.md`): the read-back is a Sync Divergence whose Base is what was sent; an Undo over the server's form merges or answers its Divergences (313) in place of asking first. Blocked by 313 for that test.
