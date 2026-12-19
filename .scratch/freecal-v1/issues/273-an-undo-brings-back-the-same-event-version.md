# 273: An Undo brings back the same Entry Version

**What to build:** ADR 0020 ("An Undo") as amended on 2026-12-13: an Undo or a redo brings back the Entry Version itself, a new Version Span on the same row, where nothing changed since; no copy. Equality stays "one row, else by canonical form" (ADR 0023). Nothing changes for the user but the Local Store's size. Split from 270 on 2026-12-13 (`.scratch/freecal-v1/drop-without-roots.md`).

- **The Undo's writes** (`history/undo.rs`): for each Entry Version whose Version Span ended with the taken-back Snapshot, open a new Version Span on it in the Undo's Snapshot, instead of writing a new Entry Version with its content.
- **An Event's History** shows the brought-back version as a line of its own, as it does a copy today.

Spec: "Calendar History". ADRs 0023 ("Event Entries, Entry Versions and Version Spans"), 0020 ("An Undo"). Layout: "By phase", P2, 273.

**Blocked by:** 275

**Status:** done

**Effort:** S

- [x] An Undo and its redo bring back the same Entry Version rows, each with a new Version Span; no Entry Version is written by them
- [x] An Event's History shows the brought-back version as a line of its own
- [x] The existing tests of the Undo pass, rewritten only where they counted Entry Versions

## Comments
- 2026-12-15 (with the user, from the discussion of 277): builds on 281's operation, which names the Event Entry by its ID. An Undo writes nothing to `event_entry` (ADR 0020).
- 2026-12-19 (implementation): Started from commit f558bfb.
  - **Decision (approved by the user 2026-12-19):** an Entry Version brought back gets its derived UTC instants computed anew (`SnapshotWriter::bring_back`, `history/mod.rs`), since `recompute_instants` updates only current versions and the time zone rules may have changed while it wasn't current. Strongest con: the Undo updates an existing row's derived columns; they aren't content, and the Local Store allows it only while the version is current, which it is by then.
  - **Decision (approved by the user 2026-12-19):** the Undo brings back a version the comparison left as its row holds it, compared by stored columns (`EntryVersionColumns`), and writes a new Entry Version where the comparison changed it (a combination, or a recurrence ID put into another form). Strongest con: an Exception whose recurrence ID only had to change form comes back as a new row, not the old one; ADR 0020 allows this ("writes an Entry Version only where it combines with later changes"), but it is a combination of form, not of content.
  - **Decision (approved by the user 2026-12-19):** only an Undo may bring back an Entry Version, checked by an assertion in every build (as in 281's review), not by the type. Strongest con: a programming error panics in release builds and does not return an error.
  - Built: `write_contents` takes, per Event Entry, `ContentAfterwards::BroughtBack { id, fields }` or `New(fields)`; `contents_afterwards` (`history/undo.rs`) decides which. An Event's History already reads by Version Span, so a brought-back version is a line of its own (`an_edit_back_by_hand_and_an_undo_each_show_a_line`, `a_delete_followed_by_an_undo_shows_as_gone_then_the_version_again`, both now run through this path).
  - Tests: `entry_versions.rs`' `an_undo_makes_one_snapshot_that_puts_the_earlier_content_back_in_a_new_row` is rewritten as `an_undo_and_its_redo_bring_back_the_same_entry_versions`; `undo.rs`' `takes_back_a_move_in_both_calendars` expects the two Events at one time in their rows' order, Dentist's row now being the older one. New unit test `an_entry_version_is_brought_back_only_by_an_undo`. No switched-off tests named 273; none switched off.
  - New terms (code only): `ContentAfterwards`, the content one Event Entry has after `write_contents`; `SnapshotWriter::bring_back`, which opens a new Version Span on an Entry Version an Undo brings back.
  - Conformance Breaches: none.
