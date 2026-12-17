# Ticket 272: the decisions for review

Ticket 272 (`.scratch/freecal-v1/issues/272-version-spans.md`) was built in commit `9cf3d2d`, which started from `0a5225e`. While building it, I took ten decisions without the user. Each is written down here for discussion, with what it is about, what was done, the alternative, and its strongest con. The ticket comment of 2026-12-17 holds the same list in short form.

## What 272 built, in brief

- An **Entry Version** holds content only (`entry_version`, unique on (`id`, `event_entry`)).
- When an Entry Version is current, and over which Snapshots, is its **Version Span** (`entry_version_span`): `begin` → `snapshot` `ON DELETE SET NULL`, `end` → `snapshot` `ON DELETE CASCADE`, `CHECK ("end" > "begin")`, all foreign keys deferred. Its indexes:
  - `entry_version_span_open`: unique on `event_entry` where `end IS NULL`, the user's Current-Version Mark.
  - `entry_version_span_event_entry`: on (`event_entry`, `entry_version`).
  - `entry_version_span_begin` and `entry_version_span_end`: partial, where not NULL.
- What an Incoming Sync took in is recorded in `incoming_entry_version` (`snapshot` with `ON DELETE CASCADE`, `entry_version` unique). Its trigger accepts only Incoming Sync Snapshots.
- The **Snapshot Writer** ends the open Version Span before it opens the next (`SnapshotWriter::open_new_version`, `core/src/history/mod.rs`). Until 198, every Entry Version an Incoming Sync writes is also taken in.
- The readers of the present read through the open Version Span: the view `current_entry_version`, the grid, what to send, and `event_entry_of`.
- The **Store Check** (`core/src/store/check.rs`) gained three invariants, each with a test that breaks it by hand:
  - `snapshot_has_version_span`
  - `version_spans_dont_overlap`
  - `taken_in_with_its_version_span`
- The trigger for one current Exception per Occurrence (277) is `entry_version_span_one_current_exception`, on the insert of a Version Span.
- Undo, redo and An Event's History still read `begin`/`end` on `entry_version`, which no longer exist. They move to the Version Spans in ticket 275.

## The decisions

### 1. More tests switched off than the ticket named

**What the ticket said:** switch off the tests of `core/tests/undo.rs` and `core/tests/event_history.rs`, and those in `core/tests/entry_versions.rs` that read ended versions; every other test passes.

**What happened:** 46 more tests in other files make an Undo or redo (Ctrl+Z, `undo_snapshot`). They fail because Undo reads the old columns. They were switched off naming 275, the same way:

- `caldav_calendars` (2)
- `caldav_first_sync` (2)
- `caldav_send` (8)
- `caldav_sync` (9)
- `guests` (1)
- `import_run` (3)
- `recurrence_scopes` (18)
- `recurring_events` (2)
- `snapshots` (1)

So were two new tests in `core/src/store/sql/mod.rs`, `every_reader_of_the_past_*`, split from tests that checked readers of the present and the past together. All of them are listed in `redesign-plan.md`, "Switched-off tests".

**Alternative:** make Undo read the Version Spans now. That is 275's work, including its choice of one shape for the readers of the past. Or cut the Undo step out of each of these tests, which changes them for a ticket that then has to change them back.

**Strongest con:** what these tests check besides the Undo goes unchecked until 275. Examples are removing an Account with its history, and a sent change in the Calendar History.

### 2. `entry_versions.rs`: rewritten, not switched off

**What happened:** its tests that read ended versions do so through SQL on `begin`/`end`, and they test the writers that 272 changed. Their SQL now reads `entry_version_span`, and they pass. Only its two Undo tests are switched off.

**Strongest con:** the ticket named that file's tests reading ended versions as switched off, so this departs from the box's letter.

### 3. The readers of the past fail silently until 275

**What happened:** these readers keep their SQL:

- `entry_versions_of`
- `snapshot_uids`
- `undo_uids`
- `uid_snapshots_after`
- `uid_around_snapshot`

Their zero-length conditions were removed, as the box asked that no `"begin" IS NOT "end"` be left. Each one's doc says it finds nothing until 275: SQLite reads a double-quoted name that isn't a column as a text literal, so `"begin"` doesn't fail, it just matches nothing.

**Alternative:** make them fail loudly, for example by naming the columns unquoted, or by reading them through a stub that returns an error.

**Strongest con:** until 275 they fail silently, not loudly (ADR 0021). That could matter if someone ran the app between 272 and 275. No real Local Store exists yet.

### 4. Two Store Check invariants dropped

**What happened:**

- `end_after_begin` is gone, because the table's `CHECK ("end" > "begin")` now holds it.
- `event_entry_begun_once_per_snapshot` is gone, because `version_spans_dont_overlap` covers it.

**Strongest con:** should the `CHECK` ever go, no query names the broken row. CODING_STANDARDS puts an invariant in the schema first and in the Store Check where the schema can't hold it, so this follows the rule, but it leaves no second net.

### 5. The instants rule stays a trigger of its own

**What the ticket said:** "a trigger refuses every update but `start_utc`/`end_utc`."

**What happened:** `entry_version` has two update triggers:

- `entry_version_content_never_changes`: no update but the instants.
- `entry_version_instants_only_while_current`: the instants change only while the Entry Version is current. This is the rule decided on 2026-11-29. It now asks whether the version has an open Version Span.

**Alternative:** one trigger holding both rules. Since 179, the layout plan has kept one trigger per rule (`entry_version` row, "one trigger per rule").

**Strongest con:** two triggers where the box speaks of one.

### 6. No trigger guards a Version Span's `begin` and `end`

**What happened:** no trigger refuses a change to a Version Span's `begin`, or a change to `end` other than from NULL. The box allows only the 277 trigger on `entry_version_span` ("it is the one trigger there").

**Strongest con:** ADR 0023's rule that a Version Span changes only in `end` rests on the Snapshot Writer alone. The Store Check doesn't catch a `begin` moved within its order either.

### 7. Indexes: one added, one removed

**What happened:**

- **Added:** `entry_version_span_event_entry` on (`event_entry`, `entry_version`). It serves the composite foreign key's lookups, the overlap rule, and 275's reads of an Event's past.
- **Removed:** `entry_version_current_start` (by start, where current). The grid now reads the open Version Spans through `entry_version_span_open`, and each one's Entry Version by row ID. The test `a_window_reads_the_open_version_spans_through_their_index` asserts this.

**Strongest con:** no index by start until 223, so reading a window costs every current Event. 274's benchmark measures it; 275 runs it again on the Version Spans.

### 8. A Calendar's removal deletes its Version Spans itself

**What happened:** `remove_calendar` (`core/src/history/versions.rs`) deletes, in order:

1. the Version Spans of the Calendar's Event Entries;
2. the taken-in rows of their versions;
3. the Event Entries and Entry Versions;
4. the Snapshots left with no Version Span and no taken-in row.

It doesn't rely on a cascade from `entry_version`, so the deferred foreign keys refuse the removal if a version is still referred to elsewhere.

**Strongest con:** one more statement to keep in step whenever a table refers to an Entry Version.

### 9. Ending a Version Span in the Snapshot that opened it is refused, for every origin

**What happened:** `CHECK ("end" > "begin")` refuses a zero-length Version Span, so one Snapshot can write an Event only once. This holds for Incoming Sync too, where 179 allowed a zero-length Entry Version. Tests: `an_event_written_twice_in_one_snapshot_is_refused` (`history/`) and `a_second_open_version_span_of_one_event_entry_is_refused` (schema).

**Strongest con:** a sync that writes one Event twice in one Snapshot fails until 198, whose merge takes in the server's version without a Version Span. Today's sync doesn't do this, and the test suite passes.

### 10. `incoming_entry_version`'s foreign keys are deferred

**What happened:** both foreign keys are `DEFERRABLE INITIALLY DEFERRED`, like the Version Span's. The layout plan didn't say.

**Strongest con:** a wrong reference is found at commit, not at the statement that made it, so the error points less precisely.

## Also for agreement

- **New terms (code only):**
  - `SnapshotWriter::open_new_version`
  - `versions::open` and `versions::take_in` (`core/src/history/versions.rs`)
  - the Store Check's `snapshot_has_version_span`, `version_spans_dont_overlap` and `taken_in_with_its_version_span`
- **Departures from the layout plan:** noted as `(changed in ticket 272: …)` on the rows `entry_version`, `entry_version_span` and `incoming_entry_version` in `.scratch/freecal-v1/redesign-layout.md`.
- **Left for 275:** `undo.rs`'s `leaves_out_its_zero_length_entry_versions` arranges a zero-length Entry Version, which can no longer exist. 275 rewrites it as a version taken in without a Version Span, or deletes it.
- **Conformance Breaches:** none.
