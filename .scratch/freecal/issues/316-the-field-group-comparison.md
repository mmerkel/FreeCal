# 316: The Field Group Comparison

**What to build:** From the Undo and Divergence decisions (2026-12-24 and 2026-12-25, `.scratch/freecal/later/undo-and-conflicts-decisions.md`), after 314. The one dialog for a Divergence of one Event and for one Event of an import compared with its Calendar (ADR 0024, "One dialog for every Divergence"), window only, on the Divergences 311 answers. It replaces the Undo Prompt, the Editor Notice's choices for a Clash and the Conflict's keep and restore; its callers come later: 291 and 301 (Stale Edit), 317 (Undo and redo), 318 (import), 205 (Conflict), 207 (Revert Change). The Event Comparison List, for several Events, is 320, which opens this dialog for one of its lines.

- **The component** (`src/lib/FieldGroupComparison.svelte`, new, through the Window Dialogs): titled "Compare '<title>'", takes one Divergence as 311 answers it and the labels of its case, and gives back a side per row, or nothing on Cancel. Only Save and Cancel close it (or OK and Cancel where 320 opens it); the caller makes the second call (311).
- **Two columns,** Theirs on the left and Ours on the right, labelled by the case: Undo "Now" / "Before"; Stale Edit "Changed meanwhile" / "Your edit"; sync "Server" / "Yours"; import "File" / "Calendar" (one column, below).
- **The rows:** one per part where Ours and Theirs differ, as 311 reports them, in the order of the editor's fields; a row for a whole Event deleted on one side ("deleted since", "comes back"). Each row chooses its side; "All theirs" and "All ours" (worded per case: "All server", "All yours", "All now", "All before", …) set every row. Each row is preset to the side 311 gives; a clashing row is preset to Theirs and marked, so Save with the presets writes nothing on a Clash.
- **The diff:** each side diffed against the Base on its side; removed red and struck through, added blue and bold, the same in black; colour is never the only mark (the strike and the weight carry it, and the screen reader reads "removed" and "added"). Text diffed by word, the description by line.
- **A Repeat Rule Clash** is one row: per side the rule in words (the editor's repeat summary, `describeRepeat`, `src/lib/repeat.ts`), the start and time zone, and that side's changed Occurrences ("12 Jan moved to 10:00", "19 Jan cancelled"), the diff marks on those lines. Where the rule agrees, each Occurrence with an Exception or Excluded Date on either side is a row group of its own, headed by its date.
- **The Unimplemented Fields** are shown in the row of the Field Group they belong to; those of no Managed Field's group are one row, "Other details" (wording open), listing property names and values as text, diffed line by line, choosable, not editable.
- **What is lost** is named from the rows above Save: the Field Groups whose chosen side drops a change and who made it ("the time, changed on the server"), or that the Event is deleted or comes back; a Recurring Event chosen whole says so ("the series and one of its events"). The Field Groups' words are the Editor Notice's (291), one table in `src/i18n/en.ts`. No button says "overwrite" or "keep".
- **The import's one column** (ADR 0024, "The import asks first"): where the Base is Ours (the Calendar), the dialog shows only the file's version diffed against the Calendar's, each row a checkbox "take the file's", unticked meaning Ours. The same component, one layout switch; the choice handed back stays Theirs or Ours.
- **A Save over a changed Event** (311's Stale Edit) answers merged, or Divergences again: the caller opens this dialog again with the new rows, the choices of rows that didn't change kept.
- **Keyboard and screen reader:** each row a radio group with its Field Group's name; "All …" as buttons; Escape is Cancel; focus starts on the first clashing row, else on Save.
- All text in `src/i18n/en.ts`; every value in a row is a stored field and untrusted text (the hostile test Event's title and an `X-` property shown as text).

Spec: US-157, US-73, US-150, US-156, US-97; "Core application interface" (Divergences); "Untrusted content". ADRs 0024 ("One dialog for every Divergence", "The import asks first"), 0017 (the Unimplemented Fields' rows). Layout: "By phase", 316.

**Blocked by:** 311

**Status:** ready-for-agent

**Effort:** M

**Version:** 0.3

- [ ] The dialog shows a Divergence from the fake core with its two columns labelled per case, a row per part that differs, the presets, the clashing rows marked; Save hands back a side per row, Cancel nothing (component tests)
- [ ] "All theirs" and "All ours" set every row; Save with the presets keeps Theirs on every Clash
- [ ] The diff marks removed, added and the same, readable without colour
- [ ] A Repeat Rule Clash row with the rule in words, the start and zone and the changed Occurrences; per-Occurrence rows where the rule agrees; a whole-Event row for a deletion
- [ ] The Unimplemented Fields in their Field Group's row and in "Other details", diffed by line (test with a hostile property value, shown as text)
- [ ] What is lost named above Save from the chosen sides
- [ ] The one-column layout for an import, handing back Theirs or Ours
- [ ] Shown again with new rows after a Save answered with Divergences, unchanged rows keeping their choice
- [ ] Keyboard and screen reader as above; one look in the real window in light and dark (`run-freecal`)

## Comments

- 2026-12-25 (batch D7 of `later/undo-and-conflicts-decisions.md`): the decisions' ticket 316 sized L, so it is split: this ticket the Field Group Comparison of one Event, 320 the Event Comparison List with the nesting, the presets of a move or split and the server line. Inferred in D7, for review: the import's one column shows each row as a checkbox "take the file's"; the diff is by word for text and by line for the description and "Other details"; a Save answered with Divergences again keeps the choices of rows that didn't change.

2026-12-25: the user approved the component's name `FieldGroupComparison.svelte` (`src/lib/`), code only.
