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

**Status:** done

**Effort:** M

- [x] `entry_version` with content only, `entry_version_span` and `incoming_entry_version`, with their keys and indexes; no `begin`, `end` or zero-length triggers left
- [x] Every write and every Incoming Sync writes Version Spans and rows of `incoming_entry_version`; a second open Version Span of one Event is refused by the Local Store (a test)
- [x] `current_entry_version`, the grid and what to send read through the open Version Span; no `"begin" IS NOT "end"` left
- [x] The tests of Undo, redo and An Event's History switched off, naming 275; every other existing test passes, rewritten only where it names the old columns
- [x] The Store Check's new and moved queries, each with a test that breaks it by hand
- [x] The trigger for one current Exception per Occurrence (277) is on the insert of an `entry_version_span`, with a test; it is the one trigger there

## Comments
- 2026-12-15 (with the user, from the discussion of 277): the table is `entry_version_span`. Opening a Version Span is the only way an Entry Version becomes current, so the trigger there covers every write.
- 2026-12-17: Started from commit 0a5225e.
- 2026-12-17 (implementation): every box done. Each decision is for review, with its strongest con:
  - **decision, for review:** besides the three files the ticket names, 46 tests elsewhere that make an Undo or redo are switched off, naming 275 (`redesign-plan.md`, "Switched-off tests"), as are the readers of the past in `store/sql/`'s `every_reader_of_the_past_*`. Their Undo reads `begin` and `end`, so they can't pass until 275. Con: what those tests check beside the Undo (removing an Account, a sent change in the history) goes unchecked until 275.
  - **decision, for review:** the tests of `entry_versions.rs` that read ended versions through SQL are rewritten onto `entry_version_span`; only its two Undo tests are switched off. Con: the ticket named that file's tests reading ended versions as switched off.
  - **decision, for review:** the readers of the past (`entry_versions_of`, `snapshot_uids`, `undo_uids`, `uid_snapshots_after`, `uid_around_snapshot`) keep their SQL without the zero-length conditions, and their doc says they find nothing until 275. SQLite reads the gone `"begin"` and `"end"` as text, so no error. Con: until 275 they fail silently, not loudly.
  - **decision, for review:** the Store Check's `end_after_begin` goes, as `CHECK ("end" > "begin")` holds it; `event_entry_begun_once_per_snapshot` goes, as `version_spans_dont_overlap` covers it. Con: a broken row is no longer named should the `CHECK` go.
  - **decision, for review:** the rule of 2026-11-29 (only the instants of a current Entry Version change) stays a trigger of its own, `entry_version_instants_only_while_current`, which reads the open Version Span. Con: two triggers on `entry_version` where the box speaks of one.
  - **decision, for review:** no trigger keeps a Version Span's `begin` and `end` from changing other than by ending it, as the box allows only the 277 trigger on `entry_version_span`. Con: ADR 0023's "a Version Span changes only in `end`" rests on the Snapshot Writer alone.
  - **decision, for review:** an extra index `entry_version_span_event_entry` on (`event_entry`, `entry_version`) for the composite key's lookups, the overlap rule and 275's reads; `entry_version_current_start` goes and the grid reads the open Version Spans through `entry_version_span_open`. Con: no index by start until 223, so a window costs every current Event.
  - **decision, for review:** a Calendar's removal deletes its Version Spans and taken-in rows itself, not by a cascade from `entry_version`, so a version still referred to elsewhere stops the removal. Con: one more statement to keep in step with the tables.
  - **decision, for review:** ending a Version Span in the Snapshot that opened it is refused for every origin, Incoming Sync too (an Event written twice in one Snapshot, a test in `history/`). Con: a sync that writes one Event twice in a page fails until 198's merge takes in without a Version Span.
  - **decision, for review:** both foreign keys of `incoming_entry_version` are deferred, as the Version Span's are. Con: a wrong reference is found at commit, not at the statement.
  - New terms (code only): `SnapshotWriter::open_new_version`; `versions::open` and `versions::take_in` (`history/versions.rs`); the Store Check's `snapshot_has_version_span`, `version_spans_dont_overlap`, `taken_in_with_its_version_span`.
  - Departures from the layout plan: noted as `(changed in ticket 272: …)` on `entry_version`, `entry_version_span` and `incoming_entry_version`.
  - Left for 275: `core/tests/undo.rs`'s `leaves_out_its_zero_length_entry_versions` arranges a zero-length Entry Version, which no longer exists; 275 rewrites it as a version taken in without a Version Span, or deletes it.
  - Conformance Breaches: none.
