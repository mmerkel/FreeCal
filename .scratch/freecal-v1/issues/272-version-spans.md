# 272: Version Spans in place of `begin` and `end`: the schema, the writers and the readers of the present

**What to build:** The second part of ADR 0023 ("Event Entries, Entry Versions and Version Spans", "What an Incoming Sync took in", "Two Current-Version Marks"): an Entry Version holds content only, and where it was the user's version is its Version Spans; the user's Current-Version Mark is the open Version Span. This replaces `begin` and `end` on `entry_version` (178) and 179's zero-length Entry Versions. Every writer and every reader of the present moves to the Version Spans here; the readers of the past (Undo, redo, An Event's History) follow in 275, and their tests are switched off until then (decision 1 of `redesign-plan.md`). Nothing changes for the user, but Undo, redo and An Event's History don't work between this ticket and 275. Split from 270 on 2026-12-13 (`.scratch/freecal-v1/drop-without-roots.md`), and split again the same day after the review of the design, to fit one session.

- **`entry_version`:** `id`, `event_entry` → `event_entry`, the managed fields, `unimplemented`; unique (`id`, `event_entry`) for the composite keys. A trigger refuses every update but the derived `start_utc`/`end_utc`.
- **`entry_version_span`** (Version Span): `entry_version`, `event_entry` (composite foreign key (`entry_version`, `event_entry`) to `entry_version` (`id`, `event_entry`)), `begin` → `snapshot` `ON DELETE SET NULL`, `end` → `snapshot` `ON DELETE CASCADE`; `CHECK ("end" > "begin")`; a partial unique index on `event_entry` where `end` is empty, the user's Current-Version Mark (no `user_version` column, decided 2026-12-13, review of the design); indexes on `begin` and `end` for the foreign keys' actions. All foreign keys `DEFERRABLE INITIALLY DEFERRED`. No triggers.
- **`incoming_entry_version`:** (`snapshot` → `snapshot` `ON DELETE CASCADE`, `entry_version`), one row per Entry Version an Incoming Sync takes in, written by every Incoming Sync Snapshot (today the First Sync's pages and 189's writer); an insert trigger refuses a row whose Snapshot isn't an Incoming Sync Snapshot. 179's triggers `entry_version_zero_length_inserted` and `_ended` (`store/schema.rs:272`) go: a merged server's version is named by its row of `incoming_entry_version` alone.
- **The writers:** the Snapshot Writer (`history/versions.rs`) and the Incoming Sync's writer end the old Version Span before they open the new one (the partial unique index is checked at once).
- **The readers of the present** read through the open Version Span: `current_entry_version` joins each Event to the Entry Version of its open Version Span; the grid reads each shown Calendar's Events through it, its whole range after every change, as today (decided 2026-12-13); what to send and the rest of `store/sql/` follow. The shape `"begin" IS NOT "end"` and its kin go (`store/sql/mod.rs:594`, `history/versions.rs:122`).
- **The Store Check** (`store/check.rs`): 179's rules on `begin` and `end` move to the Version Spans, and its zero-length rule goes; it gains: the Version Spans of one Event don't overlap; a row of `incoming_entry_version` for a version that became current with that Snapshot matches its Version Span's `begin`.
- **Switched off until 275** (`#[ignore = "until ticket 275: Undo, redo and An Event's History read the Version Spans"]`): the tests of Undo and redo (`core/tests/undo.rs`), of An Event's History (`core/tests/event_history.rs`), and those in `core/tests/entry_versions.rs` that read ended versions. The writing of Version Spans is tested at the Snapshot Writer's seam meanwhile.

Spec: "Calendar History"; "Local Store". ADR 0023 ("Event Entries, Entry Versions and Version Spans", "What an Incoming Sync took in", "Two Current-Version Marks", "Who may write", "Where the invariants are recorded"). Layout: "Tables (end state)"; "By phase", P2, 272.

**Blocked by:** 277

**Status:** ready-for-agent

**Effort:** M

- [ ] `entry_version` with content only, `entry_version_span` and `incoming_entry_version`, with their keys and indexes; no `begin`, `end` or zero-length triggers left
- [ ] Every write and every Incoming Sync writes Version Spans and rows of `incoming_entry_version`; a second open Version Span of one Event is refused by the Local Store (a test)
- [ ] `current_entry_version`, the grid and what to send read through the open Version Span; no `"begin" IS NOT "end"` left
- [ ] The tests of Undo, redo and An Event's History switched off, naming 275; every other existing test passes, rewritten only where it names the old columns
- [ ] The Store Check's new and moved queries, each with a test that breaks it by hand
- [ ] The trigger for one current Exception per Occurrence (277) is on the insert of an `entry_version_span`, with a test; it is the one trigger there

## Comments
- 2026-12-15 (with the user, from the discussion of 277): the table is `entry_version_span`. Opening a Version Span is the only way an Entry Version becomes current, so the trigger there covers every write.
