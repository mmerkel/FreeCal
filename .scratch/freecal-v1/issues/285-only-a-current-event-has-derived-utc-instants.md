# 285: Only a current Event has derived UTC instants

**What to build:** The Derived UTC instants (`start_utc`, `end_utc`) move from `entry_version` to a table of their own, one row per Event Entry with an open Version Span, keyed by `event_entry`. Today every Entry Version holds them, though only current ones are read: the grid's range query (`shown_events_sql`, `core/src/store/sql/mod.rs`) and the reader of the Store Check and the recompute (`current_instants`, the same file), both through the view `current_entry_version`. A version that isn't current keeps the instants of the rules it was written under, so an Undo that brings it back has to compute them anew (273's `SnapshotWriter::bring_back`). With this ticket, no row of the past holds derived data, and opening a Version Span computes the instants for every write the same way. Nothing changes for the user. From the discussion after 273 on 2026-12-19.

- **The table** `derived_utc_instants`: `event_entry` (primary key, → `event_entry`), `entry_version`, `start_utc`, `end_utc`, all NOT NULL; (`entry_version`, `event_entry`) → `entry_version` (`id`, `event_entry`), as the Version Span's composite key does. `start_utc` and `end_utc` leave `entry_version`, and the trigger `entry_version_instants_only_while_current` goes. `entry_version` then never changes, and `event_entry` and `entry_version_span` keep their rules (ADR 0023). `current_entry_version` takes the instants from the new table.
- **The writes** (`history/versions.rs`): `open` writes the row with `rule::span(fields)`, `end` deletes it, `insert` no longer computes instants, and `SnapshotWriter::bring_back` loses its own `write_instants`. `recompute_instants` and `write_instants` update the new table.
- **The Store Check:** a new invariant says an Event Entry has a `derived_utc_instants` row exactly when it has an open Version Span, with that span's Entry Version. `instants_are_spans` reads the new table.
- **Speed:** a benchmark on 2026-12-19 (in-memory, 10,000 current Events with 3 Entry Versions each, a week's range) measured the range query at 4.7 ms with the instants on `entry_version` and 0.55 ms with the narrow table: SQLite filters on the narrow rows before reading the wide Entry Versions. The table is also where 223's index on the end time would go, covering only current Events.
- **The `derived_` prefix:** a table whose name starts with `derived_` holds only data computed from other tables and the build: never content, recorded by no Snapshot, rebuilt by opening the Local Store when its inputs change. Not "cache", as the table is never stale or partial (the same transaction writes it, the Store Check holds it exact), nor "window", as reminders, search by date and a server's time-range queries will read it too. Recorded in ADR 0023, "Where the invariants are recorded".
- **Rejected:** the instants on `event_entry`. It saves a table, but it breaks ADR 0023's "nothing of an Event Entry ever changes", and its columns would have to be NULL for a deleted Event, a rule no single-table CHECK can hold.
- **`GLOSSARY.md`:** "Derived UTC instants" says "An Entry Version's start and end…"; it becomes the start and end of an Event Entry's current Entry Version, kept beside it.

Spec: "Local Store". ADRs 0023 ("Event Entries, Entry Versions and Version Spans", "Where the invariants are recorded"). Layout: "Tables (end state)", `entry_version`, `derived_utc_instants`, `current_entry_version`; "By phase", P2, 285.

**Blocked by:** 273

**Status:** ready-for-agent

**Effort:** M

- [ ] `entry_version` has no instants and no row of it changes; a `derived_utc_instants` row exists exactly for each open Version Span, with its Entry Version, and the Store Check reports one missing, extra or on another version
- [ ] Opening a Version Span, an Undo's bring-back included, writes the instants from the version's fields; `SnapshotWriter::bring_back` has no step of its own for them
- [ ] Opening the Local Store under other time zone rules recomputes the `derived_utc_instants` rows; the existing tests of the recompute, the range query and the Undo pass
- [ ] ADR 0023 says where the instants live and states the `derived_` prefix
- [ ] `GLOSSARY.md` follows

## Comments
- 2026-12-19 (with the user): the table's name `derived_utc_instants` (code only, after the GLOSSARY's "Derived UTC instants") and the `derived_` prefix for tables of computed data, approved by the user; `current_instants`, `cache_` and `window_` rejected.
