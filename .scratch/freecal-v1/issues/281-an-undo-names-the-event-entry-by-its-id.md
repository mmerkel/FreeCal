# 281: An Undo names the Event Entry by its ID

**What to build:** An Undo or a redo brings back an Event Entry it knows, so it names it by its ID. Today it goes through the same operations as the user's creation and change (`SnapshotWriter::create` and `replace`, called by `write` in `history/undo.rs`), which find the row by the Combined Event Key. From 277 a creation always makes a new Exception, so the Undo needs its own way first (ADR 0020).

- **The Snapshot Writer** (`history/mod.rs`): an operation that makes content current for a given Event Entry, deleted or not, ending its current Entry Version if it has one (`SnapshotWriter::make_current`). It checks the Calendar's permissions as `create` does.
- **The Undo** (`history/undo.rs`): what it brings back carries its Event Entry's ID from the ended Entry Version to the write. An Undo of a move ends the new Event Entry and makes the old one current.
- **Not here:** the pairing by recurrence ID in the comparison, and `Loaded::in_form`, which goes with 277.

Spec: "Calendar History". ADRs 0020, 0023. Layout: "By phase", P2, 281.

**Blocked by:** 279

**Status:** ready-for-agent

**Effort:** M

- [ ] An Undo of a deletion and the redo of a creation bring back the same Event Entry's ID, for a single Event, a Recurring Event and an Exception
- [ ] An Undo of a move to another Calendar makes the old Event Entry current again
- [ ] `history/undo.rs` no longer calls `SnapshotWriter::create`
- [ ] The existing tests of the Undo pass unchanged

## Comments

- 2026-12-15 (with the user): from the discussion of 277.
- 2026-12-15 (with the user): approved, code only: `SnapshotWriter::make_current`.
