# 286: A Snapshot and what it took in never change

**What to build:** The Local Store refuses every update of a Snapshot (`snapshot`) and of a record of what an Incoming Sync took in (`incoming_entry_version`), as it does for Event Entries and Entry Versions (`event_entry_never_changes`, `entry_version_never_changes`, `store/schema.rs`). Today only the code leaves them alone: every column of both is written when the row is inserted, and no code updates them (2026-12-19, from the discussion after 285's review).

- **`snapshot_never_changes`:** a `BEFORE UPDATE` trigger that refuses every update except `undoes` from a Snapshot to empty. That one is the drop's: 185 makes `undoes` `ON DELETE SET NULL`, so that an Undo whose taken-back Snapshot is dropped loses the reference, and SQLite runs that action as an update, which fires the trigger, as `entry_version_span_only_ends` allows `begin` to empty for the same reason. The exception is in the trigger from the start, so that 185 doesn't touch it. Strongest con: code could empty `undoes` by hand too and nothing would notice, as a trigger can't tell an `ON DELETE` action from a plain update.
- **`incoming_entry_version_never_changes`:** a `BEFORE UPDATE` trigger that refuses every update, without naming columns.
- **Deletes stay allowed:** the drop (185) deletes Snapshots, their `incoming_entry_version` rows go by `ON DELETE CASCADE`, and a Calendar's removal deletes the `incoming_entry_version` rows of its Entry Versions.
- **The tests:** as `an_entry_version_refuses_every_update` (`store/schema.rs`) does, an update of each column of `pragma_table_info` is refused, and for `snapshot` the update of `undoes` to empty passes. The arrange of the test at `core/tests/undo.rs:1472` updates a Snapshot's `origin` to make an edit the server's; it needs another way to get an Incoming Sync Snapshot (a real Incoming Sync, or inserting it whole).

Spec: "Local Store". ADRs 0020 (Snapshots), 0023 ("Who may write", "Where the invariants are recorded"). Layout: "Tables (end state)", `snapshot`, `incoming_entry_version`; "By phase", P2, 286.

**Blocked by:** 285

**Status:** ready-for-agent

**Effort:** S

- [ ] An update of any column of `snapshot` is refused, except `undoes` from a Snapshot to empty
- [ ] An update of any column of `incoming_entry_version` is refused
- [ ] Deleting a Snapshot still deletes its `incoming_entry_version` rows, and removing a Calendar still works; the existing tests pass, `undo.rs`'s arrange rewritten
- [ ] ADR 0023 ("Where the invariants are recorded" or "Who may write") names both triggers' rules

## Comments
