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
