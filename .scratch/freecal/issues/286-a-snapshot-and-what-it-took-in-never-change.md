# 286: A Snapshot and what it took in never change

**What to build:** The Local Store refuses every update of a Snapshot (`snapshot`) and of a record of what an Incoming Sync took in (`incoming_entry_version`), as it does for Event Entries and Entry Versions (`event_entry_never_changes`, `entry_version_never_changes`, `store/schema.rs`). Today only the code leaves them alone: every column of both is written when the row is inserted, and no code updates them (2026-12-19, from the discussion after 285's review).

- **`snapshot_never_changes`:** a `BEFORE UPDATE` trigger that refuses every update except `undoes` from a Snapshot to empty. That one is the drop's: 185 makes `undoes` `ON DELETE SET NULL`, so that an Undo whose taken-back Snapshot is dropped loses the reference, and SQLite runs that action as an update, which fires the trigger, as `entry_version_span_only_ends` allows `begin` to empty for the same reason. The exception is in the trigger from the start, so that 185 doesn't touch it. Strongest con: code could empty `undoes` by hand too and nothing would notice, as a trigger can't tell an `ON DELETE` action from a plain update.
- **`incoming_entry_version_never_changes`:** a `BEFORE UPDATE` trigger that refuses every update, without naming columns.
- **Deletes stay allowed:** the drop (185) deletes Snapshots, their `incoming_entry_version` rows go by `ON DELETE CASCADE`, and a Calendar's removal deletes the `incoming_entry_version` rows of its Entry Versions.
- **The tests:** as `an_entry_version_refuses_every_update` (`store/schema.rs`) does, an update of each column of `pragma_table_info` is refused, and for `snapshot` the update of `undoes` to empty passes. The arrange of the test at `core/tests/undo.rs:1472` updates a Snapshot's `origin` to make an edit the server's; it needs another way to get an Incoming Sync Snapshot (a real Incoming Sync, or inserting it whole).

Spec: "Local Store". ADRs 0020 (Snapshots), 0023 ("Who may write", "Where the invariants are recorded"). Layout: "Tables (end state)", `snapshot`, `incoming_entry_version`; "By phase", P2, 286.

**Blocked by:** 285

**Status:** done

**Effort:** S

- [x] An update of any column of `snapshot` is refused, except `undoes` from a Snapshot to empty
- [x] An update of any column of `incoming_entry_version` is refused
- [x] Deleting a Snapshot still deletes its `incoming_entry_version` rows, and removing a Calendar still works; the existing tests pass, `undo.rs`'s arrange rewritten
- [x] ADR 0023 ("Where the invariants are recorded" or "Who may write") names both triggers' rules

## Comments

Started from commit 871be55.

**Decisions** (approved by the user 2026-12-19, all three):

1. **The test of `undoes` to empty ignores `CHECK`s.** Until 185 loosens `CHECK ((origin = 'undo') = (undoes IS NOT NULL))`, emptying an Undo's `undoes` is refused by the `CHECK`, so `a_snapshot_refuses_every_update_but_losing_what_it_undoes` (`store/schema.rs`) sets `PRAGMA ignore_check_constraints` to test the trigger alone. Strongest con: it tests a plain update, not the `ON DELETE SET NULL` that the exception is for; 185 must test the drop of an Undo's taken-back Snapshot end to end.
2. **`snapshot_never_changes` names every other column of `snapshot`** (they must stay equal when `undoes` empties), as `entry_version_span_only_ends` does. Strongest con: a column added later must be added to the trigger by hand; the test catches one left out, as it changes each column of `pragma_table_info` together with emptying `undoes`.
3. **`from_ctrl_z` (`core/tests/undo.rs`) uses a real Incoming Sync** through Radicale: the user creates the Event, it is sent, the server renames it, the next sync takes that in. Strongest con: the test needs Radicale and is slower than inserting an Incoming Sync Snapshot whole, but the inserted one would have needed hand-written Entry Versions, Version Spans and `incoming_entry_version` rows that the Store Check would hold to.

**Built:** the triggers `snapshot_never_changes` and `incoming_entry_version_never_changes` (`store/schema.rs`, the baseline); schema tests for each and for a Snapshot's delete taking its `incoming_entry_version` rows; ADR 0023 "Who may write" names both; the layout plan's table rows note them.

**Where the rule applies:** no code updates `snapshot` or `incoming_entry_version` (`grep -rn "UPDATE snapshot\|UPDATE incoming_entry_version"`): the Snapshot Writer (`history/versions.rs`) and the Incoming Sync insert only; a Calendar's removal (`history::delete_calendar`) deletes; the one update, `undo.rs`'s arrange, is rewritten. The Store Check doesn't touch updates.

Switched-off tests: none turned off, none named this ticket.

New terms: none.

Conformance Breaches: none.

2026-12-19: Review of 871be55..e50a8f1.

- Fixed: no test held that emptying an `undoes` that is already empty is refused (the trigger requires `OLD.undoes IS NOT NULL`, but every update in the test that tried it also hit a row refused for another reason); `a_snapshot_refuses_every_update_but_losing_what_it_undoes` refuses it on a Snapshot without `undoes`, and fails with that condition taken out of the trigger.
- Fixed: the comment on `snapshot_never_changes` (`store/schema.rs`) spoke of the drop's `ON DELETE SET NULL` as if it were there; it says 185 will add it, and that until then the `CHECK` refuses that update too.
- Fixed: the test's closure `refused` held a variable `refused`; the closure is `assert_refused`.
- Fixed: 185 didn't know of the trigger's exception or of the end-to-end test decision 1 leaves it; 185 gets a box for both, and the layout plan's 185 entry a note.
- Fixed: the layout plan's two notes are in the form `(changed in ticket 286: …)`.
- Fixed: ADR 0023's Consequences listed only the Entry Version as complete at insert; they name what an Incoming Sync took in and the Snapshot, but for an Undo's `undoes`.
- Declined: the trigger names each other column by hand (Shotgun Surgery). That's decision 2, and the test that walks `pragma_table_info` catches a column left out. Strongest con: a new column means editing the trigger.
- Declined: code that empties an Undo's `undoes` by hand isn't refused once 185 loosens the `CHECK`. The ticket's strongest con and ADR 0023's sentence already name it, and no trigger can tell the cascade from code doing it. Strongest con: until a reviewer sees it, nothing catches such a write.
- Declined: a shared `OnServer::sync` in `core/tests/support/` instead of a third `let sync = || …` closure in `undo.rs`. The per-file `sync` methods differ in what they return and assert, so one shared method is a change for the P2 `/simplify`, not this ticket. Strongest con: one more copy until then.
- Declined: having `arrange_local_store` (`core/tests/support/mod.rs`) also switch off the triggers of `snapshot` and `incoming_entry_version`. Its doc names the tables it switches off, which stays true, and an arrange that inserts a Snapshot whole stays possible. Strongest con: a test that needs a changed Snapshot must insert it, as `from_ctrl_z` now syncs for real.
- Declined: commit e50a8f1 has no body. Rewriting a commit already made isn't worth it, and this commit's body carries the line. Strongest con: that commit alone doesn't say what changed.

New terms: none.

Conformance Breaches: none.
