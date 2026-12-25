# 207: The Calendar History window, with "Undo" on each line

**What to build:** The view of the Calendar History (US-83, US-155), with Revert Change on each line, and Restore Version in An Event's History. Old ticket 159 (`git show design/snapshot-line:.scratch/freecal-v1/issues/159-calendar-history-window.md`), rewritten 2026-12-25 for the Undo and Divergence decisions (`.scratch/freecal-v1/undo-and-conflicts-decisions.md`): "Undo" and "Undo this Event" go, as only Ctrl+Z makes Undos and the History windows make actions of the user (ADR 0020, "Only Ctrl+Z makes Undos; the History windows make actions of the user"). It fills the place of the Change Journal's dialog that 182 deleted, with new tests; it isn't called "Undo History" (the glossary's Undo History is what Ctrl+Z steps through).

- **The core lists Snapshots** (`history/`, a reader of its own) of all Calendars, of one, or only the user's own, newest first, in pages, as 90 days of Polls can be long. Each with its time, its origin (an action of the user, an import, a Backup restore, an Incoming Sync Snapshot, the read-only mark ("Marked read-only", wording open), an Undo or a redo naming what it took back from its `undoes`, a Restore Version naming the Event and the version, a Revert Change naming the Snapshot), its description, its Calendars with the number of Events it changed in each (read from the Version Spans that begin and end with it), and whether it is taken back (some Snapshot names it in `undoes`, 312). An empty Undo or redo says it found everything as before. Inside an Incoming Sync Snapshot it names the Events "replaced by the server's version" (190) and those "combined with a change on the server" (198's server's versions taken in without a Version Span; old 168's line). Interface types; regenerate the TypeScript types and give the fake core its answer.
- **The menus:** the ⋮ main menu's "History…" opens the dialog for all Calendars; a Calendar's menu in the sidebar (`src/lib/Sidebar.svelte`) offers "History", for Local Calendars too, filtered to it. Filters: "All Calendars" or one, and "Only my changes". Read again on "Occurrences changed".
- **Each line:** the time (`src/lib/shownTimes.ts`), what made it, the number of Events ("Change on the server · 3 Events", "Import · 120 Events", "You · 1 Event") and the Calendars; a line taken back shows it. Each Event named in a line opens that Event's History, where Restore Version is.
- **"Revert"** per line, a change on the server and a First Sync's too (ADR 0023): 314's Revert Change, which always asks, in the Field Group Comparison (316) for one Event or the Event Comparison List (320) for several, labelled "Now" / "Before", with the line "This changes N Events on the server, for everyone who shares '…'"; with nothing changed since, no list and one "Revert" button (never two dialogs in a row). It is a change of the user's: its toast names it, and Ctrl+Z takes it back. Not offered on a line taken back or one whose every Event is in a Read-only or removed Calendar; Events of a line partly there are left out and named.
- **Restore Version in An Event's History** (184's view, `src/lib/EventDetails.svelte`): each earlier version offers "Restore this version" (314), not in a Read-only Calendar; for a Recurring Event a confirmation first, saying the whole series and its events go back as they were and naming what is lost from 314's counts (Exceptions created or changed since; wording open). Its toast names it; Ctrl+Z takes it back.
- **206's merge toast** gains "Show" for several Server Event Merges, opening this window at that Incoming Sync.
- **A Snapshot dropped** (ADR 0023, "Keeping and dropping"): an Undo whose `undoes` is empty names nothing, and a line no longer has the versions to revert shows no "Revert".
- **Not here:** Restore Version of a whole Snapshot (declined; Revert Change with "All before" covers most of it). Titles and Calendar names are untrusted text.

Spec: US-83, US-84, US-148, US-155; "Calendar History"; "Toasts"; "Untrusted content". ADRs 0020 ("Only Ctrl+Z makes Undos; the History windows make actions of the user", "The Calendar History"), 0023, 0024. Layout: "By phase", "P5 and P6" (the Calendar History's listing in `history/`).

**Blocked by:** 185, 191, 198, 314, 320

**Status:** ready-for-agent

**Effort:** M

- [ ] The core lists Snapshots of all Calendars, one, or only the user's own, in pages, with time, origin (Undos, redos, Restores and Reverts as lines of their own), description, Events per Calendar and whether taken back; Incoming Sync Snapshots name replaced and combined Events
- [ ] "History…" in the main menu and "History" in a Calendar's menu; both filters work; the dialog follows "Occurrences changed"
- [ ] "Revert" asks in the Field Group Comparison or the Event Comparison List with the server line, or with one "Revert" button when nothing changed since; it reverts a change on the server and a First Sync too; none on a line taken back or left only in read-only or removed Calendars
- [ ] Each Event of a line opens its Event's History; "Restore this version" there, with the Recurring Event's confirmation; none in a Read-only Calendar
- [ ] The merge toast's "Show" opens the window at its Incoming Sync
- [ ] Core tests through the interface, the Store Check after each, including old 134's restore that ends the Conflict, now by Restore Version; component tests on the fake core written anew from US-83 and US-155, using the scenarios of the deleted `core/tests/change_journal_list.rs`, `src/App.journal.test.ts` and `windowDialogs.test.ts`'s "the Undo History" (`git show design/snapshot-line:<path>`)

## Comments

- 2026-12-25, rewritten for the Undo and Divergence decisions (batch D7 of `.scratch/freecal-v1/undo-and-conflicts-decisions.md`): Revert Change per line in place of "Undo" and "Undo this Event"; Undos, redos, Restores and Reverts as lines of their own, "taken back" read from `undoes`; An Event's History offers Restore Version. Blocked by 314 and 320 in place of 183. Inferred in D7, for review: no "Revert" on a line taken back (it would revert to as it is); the History's button reads "Restore this version".
