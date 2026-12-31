# 273: An Undo brings back the same Entry Version

**What to build:** ADR 0020 ("An Undo") as amended on 2026-12-13: an Undo or a redo brings back the Entry Version itself, a new Version Span on the same row, where nothing changed since; no copy. Equality stays "one row, else by canonical form" (ADR 0023). Nothing changes for the user but the Local Store's size. Split from 270 on 2026-12-13 (`design/before-0.1:.scratch/freecal-v1/drop-without-roots.md`).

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
- 2026-12-19: Review of f558bfb..5f5311c.
  - **Fixed:** the key of a deleted Exception named the Event Entry whose Entry Version with that recurrence ID had the highest row ID, meant as "written last". Since an Undo brings back older rows, that is no longer the one current last, and an Event's History showed another Exception's lines. Now ordered by the latest Version Span's begin (`Store::event_entry_of`, `store/sql/mod.rs`), test `of_deleted_exceptions_is_of_the_one_current_last` (`event_history.rs`).
  - **Fixed:** the tests showed row identity only for an edit's Undo and redo. New: `a_delete_and_a_create_are_undone_and_redone_with_the_same_entry_versions` and `a_move_and_an_edit_of_an_exception_are_undone_and_redone_with_the_same_entry_versions` (`entry_versions.rs`). Each checks that the Undo and the redo bring back the earlier current rows and write no Entry Version.
  - **Fixed:** comments the new code made untrue. `EntryVersionId`, `CurrentVersions` and `WriteOrder` (`store/mod.rs`) said that every write makes a new Entry Version or gives other rows; `WriteOrder` now says that a version brought back keeps its place. `entry_version_instants_only_while_current` (`store/schema.rs`), `INSTANTS_ARE_SPANS` and its test (`store/check.rs`) and `recompute_instants` said a version that isn't current keeps the instants of the rules it was written under; it keeps those of when it was last current. Also corrected: the file doc of `entry_versions.rs`, the comment in `takes_back_a_move_in_both_calendars` ("order of their rows" is the order their Entry Versions were first written), and `GLOSSARY.md`'s Entry Version ("an Undo brings back an earlier one").
  - **Fixed:** "only an Undo" in `SnapshotWriter`'s doc and `write_contents` now names the assertion that holds it (`bring_back`).
  - **Fixed:** `contents_afterwards` (`history/undo.rs`) searched `ours` as well for a version left as stored. A current version writes nothing either way, so only `theirs` is searched.
  - **Rules from the amended ADR 0020 sentence** ("the same Entry Version with a new Version Span"), where the old rule "every write makes a new Entry Version" applied:
    - `Store::event_entry_of`: fixed, above.
    - `WriteOrder` and `Occurrence::ordered`: a version brought back keeps its place (decision for review, below).
    - `CurrentVersions` and the sender's `sent` (`sync/caldav/sender.rs`): an edit followed by its Undo reads as unchanged. This is harmless, since equal rows hold equal content, which was sent.
    - The Store Check's `version_spans_dont_overlap` and `taken_in_with_its_version_span`, the readers of the past (`VERSION_SPANS`, `uid_around_snapshot`, the History's `version_spans_of` and `lines_of`) and the Undo's `taken_back`, `move_of` and `in_effect` are keyed by Version Span or Event Entry, so several spans per Entry Version fit.
    - An Undo writes no Event Entry: ADR 0020.
  - **Declined:** one helper for "same stored columns" (`EntryVersionColumns::of(a) == EntryVersionColumns::of(b)`, three sites). `write_contents` compares `Option`s, so a helper would fit only two of them, and the definition already lives in one type. Strongest con: the equality is spelled out three times.
  - **Declined:** renaming `ContentAfterwards` beside `ContentsAfterwards`, which differ by one "s". Both are new terms awaiting the user's approval, so the user chooses the names. Strongest con: they are easy to misread side by side.
  - **Declined:** skipping `write_instants` in `bring_back` when the instants are unchanged. Ticket 285 removes the write. Strongest con: until then, one UPDATE per brought-back Event.
  - **Declined:** the edge from `undo.rs` to `versions::EntryVersionColumns`. That type is the one definition of stored equality (ADR 0023), and the Undo has to decide by it. Strongest con: the Undo depends on the SQL module's column shape.
  - **Declined:** `EntryVersionColumns` lacking the Unimplemented Fields. It is "one list for writing them and for comparing them", so ticket 186's columns join it with the write. Strongest con: nothing but that doc holds it until then.
  - **Decision (approved by the user 2026-12-19):** the order of Events at one time after an Undo. Occurrences at one time are ordered by when their Entry Versions were first written (`WriteOrder`), so a version brought back keeps its old place. In `takes_back_a_move_in_both_calendars` the order after the Undo is now the order before the move, where a copy put it last. This contradicts "Nothing changes for the user but the Local Store's size", although the order is only a tie-break. Recommendation: keep it, since an Undo now puts the grid back as it was. Strongest con: a user-visible change the ticket said wouldn't happen. The other option, ordering by the latest Version Span's begin, keeps the old order but makes an Undo reorder the grid.
  - **Decision (approved by the user 2026-12-19: the assertion stays, no trigger, as something else may add a Version Span to an existing Entry Version later, so the Local Store shouldn't hold it for now):** the invariant "only an Undo brings back an Entry Version" is held by a runtime assertion (level 3 of "Invariants" in `CODING_STANDARDS.md`). The approved decision doesn't say why levels 1 and 2 don't fit. Options:
    - (1) a Local Store trigger: a Version Span on an Entry Version that already has one begins only with a Snapshot that undoes another;
    - (1) a type: `BroughtBack` with private fields, built only in `undo.rs`;
    - (2) a Store Check of the same.
    Recommendation: the trigger, as the Local Store holds the other Version Span rules. Strongest con: one more trigger on every Version Span insert, and it would replace a decision the user approved.
  - New terms (code only, not yet approved): `ContentAfterwards`, `SnapshotWriter::bring_back` (from the implementation). The review adds none.
  - Conformance Breaches: none.
