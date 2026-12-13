# 272: Version Spans: where an Event Version was the user's version, as a table of its own

**What to build:** The second part of ADR 0018 as amended on 2026-12-13 ("Events, Event Versions and Version Spans", "What an Incoming Sync took in", the two Current-Version Marks): an Event Version holds content only, and where it was the user's version is its Version Spans. This replaces `begin` and `end` on `event_version` (178) and 179's zero-length triggers. Nothing changes for the user. It comes before 185 so that the drop can drop every Snapshot after 90 days without roots. Split from 270 on 2026-12-13 (`.scratch/freecal-v1/drop-without-roots.md`).

- **`event_version`:** `id`, `event` → `event`, the managed fields, `unimplemented`; unique (`id`, `event`) for the Version Spans' composite key. A trigger refuses every update, but the derived `start_utc`/`end_utc` as today.
- **`event_version_span`** (Version Span): `event_version`, `event` (composite foreign key (`event_version`, `event`) to `event_version`), `begin` → `snapshot` `ON DELETE SET NULL`, `end` → `snapshot` `ON DELETE CASCADE`; `CHECK ("end" > "begin")`; a partial unique index on `event` where `end` is empty; indexes on `begin` and `end` for the foreign keys' actions.
- **`event.user_version`** → `event_version` (deferred), written only by a trigger on `event_version_span`: opening a span sets it; ending the current span empties it unless the same Snapshot opens another. The Snapshot Writer ends the old span before it opens the new one. An Undo still writes a new Event Version with each Version Span until 273.
- **`incoming_event_version`:** (`snapshot` → `snapshot` `ON DELETE CASCADE`, `event_version`), one row per Event Version an Incoming Sync takes in, written by every Incoming Sync Snapshot (today the First Sync's pages and 189's writer); an insert trigger refuses a row whose Snapshot isn't an Incoming Sync Snapshot. 179's triggers `event_version_zero_length_inserted` and `_ended` (`store/schema.rs:272`) and their Store Check rule go, and with them the readers' shape `"begin" IS NOT "end"` and its kin (`store/sql/mod.rs:594`, `history/versions.rs:122`).
- **`event_row`** shows each Event with its `user_version`. The grid reads each shown Calendar's Events and their versions by primary key, its whole range after every change, as today (decided 2026-12-13). Run 274's benchmark and note the numbers in 223, beside today's; a slower read is acceptable until 223.
- **Every query** naming `begin` or `end` is rewritten (`store/sql/`, `history/`, `store/check.rs`). An Event's History reads spans: one line per Version Span (`EventHistoryLine`, `history/event_history.rs`).
- **The Store Check** gains: the Version Spans of one Event don't overlap; `user_version` names the open Version Span; a row of `incoming_event_version` for a version that became current with that Snapshot matches its span's `begin`. 179's rules on `begin` and `end` move to the spans.

Spec: "Calendar History"; "Local Store". ADRs 0018 ("Events, Event Versions and Version Spans", "What an Incoming Sync took in", "Who may write", "Where the invariants are recorded"). Layout: "Tables (end state)"; "By phase", P2, 272.

**Blocked by:** 270

**Status:** ready-for-agent

**Effort:** M

- [ ] `event_version` with content only, `event_version_span`, `event.user_version` and `incoming_event_version`, with their keys, indexes and triggers; `event_row` through `user_version`
- [ ] `user_version` follows the open Version Span in every write, by the trigger only; writing it by hand outside the trigger is caught by the Store Check
- [ ] The zero-length triggers and every `"begin" IS NOT "end"` are gone; the First Sync's versions have their rows of `incoming_event_version`
- [ ] The existing tests of 178 to 184 pass, rewritten only where they name the old columns
- [ ] The Store Check's new queries, each with a test that breaks it by hand
- [ ] 274's benchmark run, with the numbers in 223
