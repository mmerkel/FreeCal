# 317: Undo and redo in the window

**What to build:** From the Undo and Divergence decisions (2026-12-23 and 2026-12-25, `.scratch/freecal/later/undo-and-conflicts-decisions.md`), after 301 in "By phase". Ctrl+Z and redo in the window on 312's and 313's core (ADR 0020, "An Undo or redo merges where nothing clashes, and asks where something does", "What can't be written is left out and named", "An Undo or redo that changes nothing is still made, empty", "The toasts"). Window only; reworks what 183 built.

- **The Undo Prompt goes** (`src/lib/AsksFirstDialog.svelte` and its test, the Window Dialogs' part for it in `src/lib/windowDialogs.svelte.ts`, its texts in `src/lib/undoTexts.ts` and `src/i18n/en.ts`): its answers ("Undo the others", "Undo all over the later changes"), the per-line "Open" and "Restore my version", and the half move's questions. Comments citing ADR 0020's gone sections ("Asking first", "Limited to one Event") go with it.
- **Ctrl+Z or redo on a Clash** opens the Field Group Comparison (316) for one Event, the Event Comparison List (320) for several, labelled "Now" / "Before" (a redo: "Now" / "Redone", wording open), every row preset and the clashing ones marked. Save writes through 311's second call; Cancel writes nothing and isn't a step, so the next Ctrl+Z asks again. A second Ctrl+Z while the dialog is open does nothing (the dialog is modal).
- **Without a Clash** the Undo is made at once, as today: "Undone: <what>" with "Redo", naming what combined with later changes where something did ("Undone: Rename Standup; combined with a later change to the location").
- **Left out, named:** the toast after an Undo with Events left out names them and why ("“Home” is read-only", "its Calendar no longer exists", "Standup stays in “X”: the move can't be taken back there"), from 313's answer; no question, no button but "Redo".
- **The empty Undo or redo** (312): "Nothing undone: Rename Standup is already as before" for one found as before; after Save with every row on "Now", "Nothing undone: all of it was changed again". Each still counts as a step, so "Redo" is offered as after any Undo.
- **"Nothing to undo"** and **"Nothing to redo"** stay.
- All text in `src/i18n/en.ts`; titles and Calendar names in the toasts are untrusted text.

Spec: US-146, US-150; "Calendar History"; "Toasts"; "Untrusted content". ADRs 0020, 0024. Layout: "By phase", 317.

**Blocked by:** 313, 320

**Status:** ready-for-agent

**Effort:** S

**Version:** 0.3

- [ ] Ctrl+Z over a later change to the same Field Group opens the Field Group Comparison labelled "Now" / "Before"; over several Events, the Event Comparison List; Save writes and the next Ctrl+Z moves on; Cancel writes nothing (component tests on the fake core)
- [ ] An Undo without a Clash is made at once with its toast, naming what combined
- [ ] Events left out are named in the toast with why
- [ ] The empty Undo's two toasts, each with "Redo"
- [ ] `AsksFirstDialog` and its texts gone; nothing in the window calls an Undo limited to one Event
- [ ] Before building: which Undo the toast's "Redo" takes back is discussed with the user (comment of 2026-12-31 on it), and the outcome is built and tested
- [ ] One run in the real window (`run-freecal`): a rename undone over a later move combines, over a later rename asks

## Comments

- 2026-12-25 (batch D7): inferred in D7, for review: a redo's dialog labels its columns "Now" / "Redone" (wording open); the toast of an Undo that combined names what it combined with.
- 2026-12-31 (session 3 of the 0.1 plan): Not in 0.1 (`release-0.1.md`). The Undo Prompt and its answers, which "The Undo Prompt goes" names, are already deleted by 329; what replaces 329's blocked Undo starts from its toasts.
- 2026-12-31, the user, on a finding declined in 329's review: the toast's "Redo" calls the redo itself (`Core::redo`), so where the Calendar of the Undo the toast names is marked read-only while the toast shows, it redoes an older Undo. The user's idea, to be discussed with them in this ticket: the button sends the ID of the Undo's Snapshot. Starting point: where the next Undo to redo isn't that one, nothing is written and the toast says why (for this case the text exists: "Can't redo: the calendar "Home" is read-only."); Ctrl+Shift+Z names no Undo and stays as it is. It needs a change in the core, so this ticket is no longer the window only: the redo takes the ID, and the Undo's answer carries it again (`Undone.undo`, removed in 329's review as unused). Alternative: the toast loses "Redo" once the Calendar is marked. Strongest con of refusing: a button that is offered but doesn't work.
