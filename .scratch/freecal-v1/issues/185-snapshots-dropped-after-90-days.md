# 185: Snapshots dropped after 90 days

**What to build:** The dropping of old Snapshots (ADR 0023, "Keeping and dropping"): every Snapshot older than 90 days goes, with no exception, and an Entry Version goes once nothing refers to it. Old ticket 148 (`git show design/snapshot-line:.scratch/freecal-v1/issues/148-snapshots-dropped-after-90-days.md`) on 270's tables, plus "since before <date>" in An Event's History (from old 160). No window work beyond that line's text. Rewritten after the discussion of 2026-12-13 (`.scratch/freecal-v1/drop-without-roots.md`): no roots, no edges to Snapshots, no Sync-only Snapshots, no gaps.

- **One rule** (`history/drop.rs`), in one Database Transaction: delete the Snapshots older than 90 days; with them go the Version Spans that ended with them (`end` `ON DELETE CASCADE`, 272), `begin` empties itself (`ON DELETE SET NULL`), and so does an Undo's `undoes`; then delete the Entry Versions nothing refers to (no Version Span, no row of `incoming_entry_version`; later `server_version`, 188, and a Conflict Event Entry's Last Agreed Version, 190) and the Events no Entry Version refers to. Every reference to an Entry Version is a foreign key checked at commit, so a drop that deletes one still referred to is refused whole. Written so that a new kind of reference is one entry in the drop's list of references.
- **An Undo or redo whose taken-back Snapshot was dropped** (ADR 0020, "An Undo"; ADR 0023, "Keeping and dropping"; rewritten 2026-12-25): since 312, `undoes` is on an Undo or a redo, `UNIQUE`, with `ON DELETE SET NULL`, and the drop relies on it. Such an Undo can no longer be redone: redo stops at it ("Nothing to redo"), rather than passing over it to an older Undo the user may not remember, and a redo of it is refused (`history/undo.rs`), as what it would bring back (a move's two Calendars) is read from the Snapshot it took back. Likewise a redo whose Undo was dropped is where Ctrl+Z stops. The toast and the Calendar History name what it took back as "a change from before <date>".
- **An empty Undo or redo goes with the drop that empties its `undoes`** (ADR 0020, "An Undo or redo that changes nothing is still made, empty"; 312 writes them): one that changes nothing exists only to mark its target taken back, so once the target is gone it goes too, in the same Database Transaction. Removing a Calendar follows the same rule (ADR 0023, "Removing a Calendar"): a Snapshot left without Version Spans or Entry Versions taken in goes, an Undo or redo only once its `undoes` is empty too.
- **When:** at start and once a day while FreeCal runs, in a Database Transaction of its own, replacing the Change Journal's 90-day removal that 182 took out. Not at the start of each write, so a write never pays for a drop.
- **Ctrl+Z and redo** reach only kept Snapshots; the oldest kept is the last Ctrl+Z reaches.
- **An Event's History** (184; ADR 0023, "An Event's History"): its oldest line, the Version Span whose `begin` is empty, reads "since before <date>", the date 90 days before now. This replaces 184's handling of a gap (`lines_of`, its "deleted" line), as the kept Snapshots have none.
- **The Store Check** passes after a drop: every Undo or redo that names a Snapshot names an older one (no longer that it exists); no empty Undo or redo names none; no Snapshot is older than 90 days plus a day.

Spec: US-83, US-84, US-148; "Calendar History". ADRs 0023 ("Keeping and dropping", "An Event's History"), 0020 ("An Undo", "A redo", "An Undo or redo that changes nothing is still made, empty"). Layout: "Tables (end state)"; "Seams for `/tdd`", 1 (`history/drop.rs`); "By phase", P2, 185.

**Blocked by:** 182, 275, 312

**Status:** ready-for-agent

**Effort:** M

- [ ] Snapshots older than 90 days are dropped in one Database Transaction, with the Version Spans that ended with them, then the Entry Versions and Events nothing refers to
- [ ] A drop that deletes an Entry Version still referred to is refused at commit (a test that breaks the rule by hand; ADR 0023 rejects generated histories)
- [ ] An Event unchanged for more than 90 days is still there after a drop, and so is every Calendar as the user sees it (the clock set forward)
- [ ] The drop runs at start and once a day
- [ ] An Undo whose taken-back Snapshot was dropped can't be redone: redo stops at it and a redo of it is refused; a redo of an Undo of a move whose move was dropped neither deletes nor splits the Event; a redo whose Undo was dropped is where Ctrl+Z stops
- [ ] An empty Undo and an empty redo go with the drop that empties their `undoes`; one whose target is kept stays
- [ ] An Event's History reads "since before <date>" after a drop, with no "deleted" line
- [ ] A shown History is read again after a drop that changes it (added 2026-12-18, review of 275): the window reads it again only when the Event's key or `madeBy` changes (`historyKey`, `src/lib/EventDetails.svelte`), and a drop leaves `madeBy` as it is unless the Snapshot that made the current version goes; widen `historyKey` or read it again on a Signal the drop sends, and test that the dropped lines leave a shown History
- [ ] The drop's list of references is one entry each, ready for 188 and 190; the Store Check passes after every scenario
- [ ] (added 2026-12-19, review of 286) The drop's emptying of an Undo's or redo's `undoes` is the one update the trigger `snapshot_never_changes` (`store/schema.rs`) lets through, `undoes` from a Snapshot to empty with every other column unchanged: a test drops an Undo's taken-back Snapshot end to end, and the `ignore_check_constraints` in `a_snapshot_refuses_every_update_but_losing_what_it_undoes` goes with the `CHECK` 312 loosens

## Comments

- 2026-12-13: Discussion with the user of the drop's roots and edges (`.scratch/freecal-v1/drop-without-roots.md`): every Snapshot goes after 90 days, so the kept Snapshots have no gaps.
  - Decided: (i) an Undo no longer keeps the Snapshot it takes back; once that is dropped the Undo can't be undone. (ii) Version Spans in place of `begin` and `end`, the Event's own row with both marks, `incoming_event_version` in place of the zero-length Event Version (new ticket 270). (iii) Conflict Expiry: an open Conflict ends with the server's version after 90 days (190, 205, 206).
  - Rewritten on that: this ticket, ADRs 0018 to 0020, `GLOSSARY.md`, `spec.md`, tickets 188, 189, 190, 198, 205, 206, 207 and 223, the layout and the plan. Sync-only Snapshots (review of 184) and the zero-length Event Version are gone.
  - Terms approved: glossary **Version Span** and **Conflict Expiry**, and the rule that in Internals terms and code names Event means one single Event, Recurring Event or Exception; code only `event` (the table, replacing `combined_event_key`, approved earlier the same day), `event_version_span`, `user_version`, `server_version`, `incoming_event_version`, `event_row` (the view). Rejected names: `combined_event_key` (the row holds the marks and is the Event, not its key), `occurrence`, and new words for the union (Event Component, Block, Slot, Occasion and others).
- 2026-12-13, later (with the user): `incoming_version` renamed `incoming_event_version`; above, the new name throughout.
- 2026-12-25: rewritten for the Undo and Divergence decisions (batch D6 of `.scratch/freecal-v1/undo-and-conflicts-decisions.md`): an Undo's or redo's emptied `undoes` stops redo or Ctrl+Z at it (`taken_back` and the Undo of an Undo are gone with 312); an empty Undo or redo goes with the drop that empties its `undoes`. Blocked by 312, which makes `undoes` `UNIQUE` with `ON DELETE SET NULL` and writes the empty ones.
