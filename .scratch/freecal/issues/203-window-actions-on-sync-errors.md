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
- **More than shown** (decided 2027-01-01, built with 201): "Send" approves the numbers the dialog shows. Where it would change more or delete more by then, nothing is sent, and the dialog opens again with the new numbers.
- **Through the Window Dialogs** (`src/lib/windowDialogs.svelte.ts`); all text in `src/i18n/en.ts`; Calendar names are untrusted text, shown as text only. The fallback text of 201 goes.

Spec: US-98; the status indicator under the frontend; "Untrusted content". ADR 0019 ("The Mass-Change Guard"). Layout: "By ticket", 201.

**Blocked by:** 201

**Status:** done

**Effort:** S

**Version:** 0.1

- [x] A paused Calendar's line has the pause mark and "Paused"; the mark opens the dialog with the numbers and "Send", which calls the core; an unsent Event's reason says paused
- [x] The status indicator shows Paused, after a Sync Error and before Offline; the tray icon's image for it is made (the tray shows no overall status before 23, which shows it)
- [x] A refused "Send" reads the Sync Status again and shows nothing more
- [x] The fallback text of 201 is gone
- [x] Component tests on the fake core for each rule; one look in the real window (`run-freecal`)

## Comments

- 2026-12-25 (with the user): a Calendar with the read-only mark has no Unsent Change and no open Conflict (ADR 0019, "When the server refuses changes"), so setting the mark from the Calendar's menu (120's) asks as the bar does, and "Stop waiting" on a Calendar already marked goes.
- 2026-12-31 (session 3 of the 0.1 plan): reduced to "Send"; the rest is 339.
- 2027-01-01, the user, before the run of part B, 192 to 18: a clickable mark in place of a "Send" in the sidebar's text, with the look, the dialog and the texts above. Alternatives: the general Sync Error mark; an entry in the ⋮ menu. Strongest con, accepted: one click more than a direct "Send", and a symbol is easy to overlook, which the word "Paused" makes up for until 202. Paused is a Sync Status of its own (201).
- 2027-01-01 (build, in the run of part B, 192 to 18): Started from commit 23f05c68534f1befe7969d5ad0aaf5ccf619246c. Built with 201 in one commit; no fallback text was ever needed.
  - **Decisions, for review** (the user was away):
    1. The box of the tray icon is narrowed: the tray shows FreeCal's own icon and no status before 23 (unassigned), so here only its images are made (`src-tauri/icons/tray/paused.png`, `tray-dev/paused.png`), and 23 is amended. Alternative: bring the tray's status forward from 23. Strongest con: until 23 a pause isn't seen with the window closed.
    2. The pause mark is the Status Mark itself, an amber disc with dark bars, in the sidebar too. Alternative: a plain pause symbol in amber. Strongest con: Conflict is amber as well, told apart by its shape alone.
    3. The dialog follows the numbers while it is open, and stays open with the last ones if the pause ends meanwhile; "Send" is then refused and nothing more shows. Alternative: close it. Strongest con: for that moment it asks about a pause that is over.
    4. A "Send" that fails otherwise (Offline, a Sync Error) shows nothing of its own either, as the Sync Status says it; it is a Log line too. Alternative: a message at the bottom of the window. Strongest con: where the Local Store fails before the sync starts, only the Log says so, as with "Sync now".
    5. While a sync the user started runs, or one of over a second, the small line says "Syncing…" and the mark stays. Alternative: "Paused" throughout. Strongest con: the word changes at a slow Poll.
    6. The quit dialog gives the same reason as the Event details: "Work": its calendar is paused. Alternative: a text of its own. Strongest con: it reads a little oddly after the Calendar's name, and the line below promises that the changes are sent at the next start, which isn't so for a paused Calendar.
  - **Builds on:** 201, decisions 1, 2 and 3.
  - **Near misses:** decision 6's text "They'll be sent the next time FreeCal starts." is untrue of a paused Calendar, as it is where writes are refused; the quit flow is 18's.
  - **New terms, all code only:** `heldBack`, what the Mass-Change Guard holds back in a Calendar, also while it syncs; `reviewingPaused`, the open dialog.
  - **Looked at in the real window** (Radicale, a Recurring Event with 11 Exceptions deleted): the mark, "Paused", the indicator, the dialog, and "Send", after which the server no longer had the Event.
  - **Conformance Breaches:** none
  - Switched-off tests: none. Follow-up tickets: none; 23 is amended.
- 2027-01-01: Review of 23f05c6..59d1f42, in the run of part B, 192 to 18, together with 201.
  - **Fixed:**
    - Decision 4 is changed (ADR 0021: a Log line only where a failure can't be shown). A "Send" that fails, other than by the refusal, shows a message at the bottom of the window: "The changes couldn’t be sent: {error}" (new text, for approval). Before, a failure of the Local Store before the sync started was only in the Log. Strongest con: Offline or a Sync Error is then said twice, by the message and by the Sync Status.
    - The pause mark and "Send" stay beside a Sync Error of the Calendar (201, decision 1).
    - The dialog went back to the numbers it opened with once the pause ended; it keeps the last ones, as decision 3 says.
    - `ICONS.md` claimed that all discs differ by shape; the lists of what the Window Dialogs hold name this dialog (`GLOSSARY.md`).
  - **Decisions, for review:** 1, 2, 3, 5 and 6 stay as built. Decision 6's untrue line in the quit dialog is settled by 18's texts of 2027-01-01.
  - **Declined:** the quit dialog's text now (18 has it); a token for the mark's 14 px, which one rule uses.
  - **New terms:** "pause mark", the Status Mark of a paused Calendar as a button (glossary, or "the Paused Status Mark" instead); code only: `heldBackIn`, `pausedText`, `PausedDialog`, `reviewPaused`, and those of the build.
  - Stop: none. Near misses: none.
  - **Conformance Breaches:** none
  - Follow-up tickets: none. 227, decision 3, is of the same kind and still for review: a "Sync now" that fails to start is only a Log line.
- 2027-01-01, the user, on the decisions the part's report listed to keep as built: ok, they stay, the internal ones and the code names of the comments above included.
- 2027-01-01 (from ticket 201, opened again): "Send" passes the numbers the dialog shows; where they have grown, the dialog opens again with the new ones (201's last build comment, decision 1).
