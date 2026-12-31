# 318: The import asks first: copy, replace or compare

**What to build:** From the Undo and Divergence decisions (2026-12-24 and 2026-12-25, `.scratch/freecal/later/undo-and-conflicts-decisions.md`), after 317. Where Events of the file already exist in the Target Calendar (same UID), the import's one choice is copy, replace or compare (ADR 0024, "The import asks first: copy, replace or compare"; ADR 0022's "replace"). Core and window; reworks what 58 and 59 built.

- **The choice** (`ExistingEvents`, `core/src/import/mod.rs:198`): `Update` becomes `Replace` (the file's versions put in their place, the default), `Copy` stays (new UIDs), `Skip` goes (compare with "All ours" does it), `Compare` is new. `ImportOutcome`'s `skipped` goes; the types regenerated (`FREECAL_WRITE_TYPES=1 cargo test -p freecal-core`), the fake core's samples follow.
- **Compare** is a Two-Way Comparison (309's), not a Divergence: Base equal to Ours, the Calendar's current state, Theirs the file's version, so only the file's side changed anything and every row is preset to Ours, the Calendar. It always answers with the Divergences (311's type), one per UID that differs, computed in the import's Database Transaction and carrying the import with its Snapshot read; the Events new to the Calendar are part of the action and written with the second call. UIDs the file holds unchanged give no row. A Recurring Event whose rule differs is one Repeat Rule Clash row.
- **The second call** (311's) writes the new Events and the chosen rows as one Snapshot of origin import; a Save over a Calendar changed since the preview is a Stale Edit as for any Divergence. With every row on Ours and no new Event it writes nothing, and the toast says the import changed nothing.
- **Every choice is an edit on the preview's read** (added 2026-12-26, the review of 303's decisions, with the user): the preview names the Snapshot it read at, and the import, whichever the choice, hands it back to the Snapshot Writer (`SnapshotRead::Handed`, in place of `NothingReadBefore`, `core/src/lib.rs`). "Replace" over an Event changed since the preview, deleted since, or made since under a UID the preview counted as new, is a Stale Edit: the Base is that UID at the preview's Snapshot, Ours the file's version, Theirs the current state; merged and saved where there is no Clash, else nothing is written and the import answers with the Divergences, as "Compare"'s second call does. "Copy" writes over no Event, so a change since the preview leaves it as it is. A preview's Snapshot older than the oldest kept or newer than the newest is refused as unknown (303), as for an edit.
- **The window** (`src/lib/ImportDialog.svelte`): the preview's choice offers "Replace with the file's" (preset), "Import as copies" and "Compare"; "Skip" goes. "Compare" opens the Field Group Comparison (316) in its one-column layout for one Event, the Event Comparison List (320) for several, labelled "File" and "Calendar". Cancel there returns to the preview, nothing written.
- **The Mass-Change Guard** (201) doesn't count the import's choices, as today: the preview's confirmation and the dialog's Save are the approval.
- Unimplemented Fields compared as rows of their Field Groups and "Other details"; every field of the file is untrusted.

Spec: US-97, US-96, US-99, US-157; "Import and export"; "Core application interface" (Divergences); "Untrusted content". ADRs 0024 ("The import asks first: copy, replace or compare", "The Two-Way Comparison"), 0022, 0017. Layout: "By phase", 318.

**Blocked by:** 309, 311, 320

**Status:** ready-for-agent

**Effort:** M

**Version:** 0.3

- [ ] "Replace" puts the file's versions in place of the Calendar's; "Copy" adds them with new UIDs; `Skip` gone (tests through the core interface)
- [ ] "Compare" writes nothing and answers one Divergence per UID that differs, each row preset to the Calendar's, with a Repeat Rule Clash row where the rule differs; unchanged UIDs give none
- [ ] The second call writes the new Events and the chosen rows in one Snapshot of origin import, which Ctrl+Z takes back whole; all on the Calendar's side and nothing new writes nothing
- [ ] A Save after the Calendar changed since the preview is merged or answers the Divergences again
- [ ] Every choice hands the preview's Snapshot to the Snapshot Writer; "Replace" over an Event changed, deleted or made since the preview is merged without a Clash, else writes nothing and answers the Divergences; "Copy" is unaffected (tests through the core interface)
- [ ] The preview offers the three choices, "Replace" preset; "Compare" opens the one-column dialog labelled "File" and "Calendar"; Cancel returns to the preview (component tests on the fake core)
- [ ] The hostile test Event imported with "Compare" shows its fields as text

## Comments

- 2026-12-25 (batch D7): inferred in D7, for review: the Events new to the Calendar are written with the second call, so a Cancel in the dialog imports nothing (not even the new ones); Cancel returns to the preview rather than closing the import.

2026-12-26: gains that every import choice is an edit on the preview's read (the review of 303's decisions, with the user): until now only "Compare" carried the preview's Snapshot, and an import wrote as if it had read nothing before (`SnapshotRead::NothingReadBefore`).
