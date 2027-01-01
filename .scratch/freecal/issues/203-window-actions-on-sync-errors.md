# 203: "Send" on a paused Calendar

**What to build:** **Reduced for 0.1** (`release-0.1.md`), built together with 201: the mark, the words and the action for the Sync Status Paused that 201 adds to the core. The window's part of old ticket 22 (`git show design/snapshot-line:.scratch/freecal-v1/issues/22-mass-change-guard.md`). The "writes refused" bar and the read-only mark's confirmation are 339.

- **The pause mark:** a paused Calendar's line in the sidebar (`src/lib/Sidebar.svelte`, `src/lib/syncDisplay.svelte.ts`) carries a pause symbol in the warning colour at its right, before the ⋮ button: a button of its own, beside the line's switch and not inside it, always visible, also while the Calendar syncs, and looking like a button under the pointer. The small line under the name says "Paused". The status indicator and the tray icon show Paused with the same symbol (a new `src-tauri/icons/src/mark-paused.svg`).
- **The dialog:** a click on the mark opens it, with the numbers, "Cancel" focused, and "Send", which calls 201's call for that Calendar.
- **Texts** (agreed 2027-01-01), singular forms to match:

  | Where | Text |
  |---|---|
  | Line under the name, overall status | Paused |
  | Only deletions | Paused: 120 events would be deleted on the server. |
  | Only changes | Paused: 30 events would be changed on the server. |
  | Both | Paused: 30 events would be changed and 120 deleted on the server. |
  | The mark's tooltip | the sentence above, then "Click to review." |
  | Dialog title | Send the changes to “Work”? |
  | Dialog | the sentence above, then "If you didn’t mean this, cancel and undo the changes." |
  | Event details | Not yet synced: its calendar is paused |

- **Refused:** A refused "Send" (the Calendar is no longer paused) reads the Sync Status again and shows nothing more.
- **Through the Window Dialogs** (`src/lib/windowDialogs.svelte.ts`); all text in `src/i18n/en.ts`; Calendar names are untrusted text, shown as text only. The fallback text of 201 goes.

Spec: US-98; the status indicator under the frontend; "Untrusted content". ADR 0019 ("The Mass-Change Guard"). Layout: "By ticket", 201.

**Blocked by:** 201

**Status:** ready-for-agent

**Effort:** S

**Version:** 0.1

- [ ] A paused Calendar's line has the pause mark and "Paused"; the mark opens the dialog with the numbers and "Send", which calls the core; an unsent Event's reason says paused
- [ ] The status indicator and the tray icon show Paused, after a Sync Error and before Offline
- [ ] A refused "Send" reads the Sync Status again and shows nothing more
- [ ] The fallback text of 201 is gone
- [ ] Component tests on the fake core for each rule; one look in the real window (`run-freecal`)

## Comments

- 2026-12-25 (with the user): a Calendar with the read-only mark has no Unsent Change and no open Conflict (ADR 0019, "When the server refuses changes"), so setting the mark from the Calendar's menu (120's) asks as the bar does, and "Stop waiting" on a Calendar already marked goes.
- 2026-12-31 (session 3 of the 0.1 plan): reduced to "Send"; the rest is 339.
- 2027-01-01, the user, before the run of part B, 192 to 18: a clickable mark in place of a "Send" in the sidebar's text, with the look, the dialog and the texts above. Alternatives: the general Sync Error mark; an entry in the ⋮ menu. Strongest con, accepted: one click more than a direct "Send", and a symbol is easy to overlook, which the word "Paused" makes up for until 202. Paused is a Sync Status of its own (201).
