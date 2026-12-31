# 207: The Calendar History window, to view only

**What to build:** The view of the Calendar History (US-83). **Reduced for 0.1** (`release-0.1.md`, ADR 0027): it is only looked at; Revert Change, Restore Version and the lines for them are 340. If 0.1 takes too long, this is the first ticket to be postponed, as the mark on a replaced change also shows in the Event's History (332). Old ticket 159 (`git show design/snapshot-line:.scratch/freecal-v1/issues/159-calendar-history-window.md`), rewritten 2026-12-25 for the Undo and Divergence decisions (`.scratch/freecal/undo-and-conflicts-decisions.md`): "Undo" and "Undo this Event" go, as only Ctrl+Z makes Undos and the History windows make actions of the user (ADR 0020, "Only Ctrl+Z makes Undos; the History windows make actions of the user"). It fills the place of the Change Journal's dialog that 182 deleted, with new tests; it isn't called "Undo History" (the glossary's Undo History is what Ctrl+Z steps through).

- **The core lists Snapshots** (`history/`, a reader of its own) of all Calendars, of one, or only the user's own, newest first, in pages, as 0.1 drops nothing. Each with its time, its origin (an action of the user, an import, a Backup restore, an Incoming Sync Snapshot, an Undo or a redo naming what it took back from its `undoes`), its description, its Calendars with the number of Events it changed in each (read from the Version Spans that begin and end with it), and whether it is taken back (some Snapshot names it in `undoes`, 312). Inside an Incoming Sync Snapshot it names the Events whose change by the user was "replaced by the server's version" (332), one deleted on the server too. Interface types; regenerate the TypeScript types and give the fake core its answer.
- **The menus:** the ⋮ main menu's "History…" opens the dialog for all Calendars; a Calendar's menu in the sidebar (`src/lib/Sidebar.svelte`) offers "History", for Local Calendars too, filtered to it. Filters: "All Calendars" or one, and "Only my changes". Read again on "Occurrences changed".
- **Each line:** the time (`src/lib/shownTimes.ts`), what made it, the number of Events ("Change on the server · 3 Events", "Import · 120 Events", "You · 1 Event") and the Calendars; a line taken back shows it. Each Event named in a line opens that Event's History, where the replaced version can be read. An Event that is gone has no details to open and is named only.
- **Not here:** any action on a line (340), dropped Snapshots (185). Titles and Calendar names are untrusted text.

Spec: US-83; "Calendar History"; "Untrusted content". ADRs 0027, 0020 ("The Calendar History"), 0023. Layout: "By phase", "P5 and P6" (the Calendar History's listing in `history/`).

**Blocked by:** 312, 332

**Status:** ready-for-agent

**Effort:** M

**Version:** 0.1

- [ ] The core lists Snapshots of all Calendars, one, or only the user's own, in pages, with time, origin (Undos and redos as lines of their own), description, Events per Calendar and whether taken back; Incoming Sync Snapshots name the Events whose change was replaced
- [ ] "History…" in the main menu and "History" in a Calendar's menu; both filters work; the dialog follows "Occurrences changed"
- [ ] Each Event of a line opens its Event's History; one that is gone is named without a link
- [ ] Core tests through the interface, the Store Check after each; component tests on the fake core written anew from US-83, using the scenarios of the deleted `core/tests/change_journal_list.rs`, `src/App.journal.test.ts` and `windowDialogs.test.ts`'s "the Undo History" (`git show design/snapshot-line:<path>`)

## Comments

- 2026-12-25, rewritten for the Undo and Divergence decisions (batch D7 of `.scratch/freecal/undo-and-conflicts-decisions.md`): Revert Change per line in place of "Undo" and "Undo this Event"; Undos, redos, Restores and Reverts as lines of their own, "taken back" read from `undoes`; An Event's History offers Restore Version. Blocked by 314 and 320 in place of 183. Inferred in D7, for review: no "Revert" on a line taken back (it would revert to as it is); the History's button reads "Restore this version".
- 2026-12-31 (session 3 of the 0.1 plan): reduced to viewing. It needs `undoes` (312) and what 332 records; none of its earlier blockers. A restored Backup's line works once 11 adds the origin.
