# 273: An Undo brings back the same Entry Version

**What to build:** ADR 0020 ("An Undo") as amended on 2026-12-13: an Undo or a redo brings back the Entry Version itself, a new Version Span on the same row, where nothing changed since; no copy. Equality stays "one row, else by canonical form" (ADR 0023). Nothing changes for the user but the Local Store's size. Split from 270 on 2026-12-13 (`.scratch/freecal-v1/drop-without-roots.md`).

- **The Undo's writes** (`history/undo.rs`): for each Entry Version whose Version Span ended with the taken-back Snapshot, open a new Version Span on it in the Undo's Snapshot, instead of writing a new Entry Version with its content.
- **An Event's History** shows the brought-back version as a line of its own, as it does a copy today.

Spec: "Calendar History". ADRs 0023 ("Event Entries, Entry Versions and Version Spans"), 0020 ("An Undo"). Layout: "By phase", P2, 273.

**Blocked by:** 275

**Status:** ready-for-agent

**Effort:** S

- [ ] An Undo and its redo bring back the same Entry Version rows, each with a new Version Span; no Entry Version is written by them
- [ ] An Event's History shows the brought-back version as a line of its own
- [ ] The existing tests of the Undo pass, rewritten only where they counted Entry Versions

## Comments
- 2026-12-15 (with the user, from the discussion of 277): builds on 281's operation, which names the Event Entry by its ID. An Undo writes nothing to `event_entry` (ADR 0020).
