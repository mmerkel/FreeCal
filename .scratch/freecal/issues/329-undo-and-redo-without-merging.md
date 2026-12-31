# 329: Undo and redo without merging

**What to build:** An Undo or a redo happens only without a Divergence (ADR 0027): the step is taken back whole, or it is blocked with a toast and stays the next one. The code that merges or asks inside Undo is deleted, not switched off (tag `design/before-0.1` keeps it).

- **When a step is blocked:** for every Event it changed (a UID in one Calendar), the current Entry Versions, that of the Event without recurrence ID and of each Exception, must be those the step left behind. Any other set blocks, also where the later change touched another part or came to the same content. The check compares Entry Versions, not content, as the check for a Stale Edit does, so an Undo that brought the versions back lifts the block.
- **What can't be written blocks too:** a step partly in a Read-only Calendar (the user's mark or the server's refusal, `ReadOnly::calendar_read_only`, `core/src/read_only.rs`), and a move whose other Calendar was removed. Of an import into several Calendars, one of them removed since, only the rest is left, and is taken back as a whole step. The block by a removed Calendar is permanent in 0.1.
- **Passed over, as today:** a step whose every Event is in a Read-only Calendar, until the mark goes (ADR 0020, "Snapshots only in Read-only Calendars aren't in the list"). A step whose Event the server changed or deleted since is no longer passed over but blocks.
- **The core's answer** (`core/src/history/undo.rs`): `UndoReply` is done, blocked with the reason, or nothing to take back. The reasons are the Event changed on the server (with its title), the Read-only Calendar (with its name), the removed Calendar. Where several apply, a Calendar's reason comes before an Event's; of several Events, the first by title is named.
- **Is a sync the only cause?** The steps are taken back newest first, so a later change of the user's own should always be taken back before. This ticket checks that, also for steps passed over in a Read-only Calendar and back in the list later, and for a redo. If it holds, a block by one of the user's own Snapshots is a bug that stops FreeCal (ADR 0021); if not, that cause gets a text of its own, to be agreed with the user.
- **The window:** a blocked step shows its text as a toast that stays, as one reporting a problem does (`src/lib/Toast.svelte`). The toast after an Undo keeps "Redo", which calls the redo itself (`Core::redo`): the next change's toast replaces it, so the newest Undo is the one it names.
- **What goes:** in the core `AsksFirst`, `UndoAnswer`, `LeftOut`, `LeftOutReason`, `MoveSideTakenBack`, `LaterChange`, the comparison inside Undo (`compared`, `later_changes`, `changed`, `side`), the Undo limited to one Event and `Core::undo_snapshot` with its command (after this ticket nothing calls it); in the window `AsksFirstDialog.svelte` with its test, `answerAsksFirst`, "Restore my version" and the texts `undo.ask.*`, `undo.leftOut.*`, `undo.by.*`. Putting a version back in the recurrence ID's stored form stays, as a step that isn't blocked still has to leave everything as before.

Texts, exactly as in `release-0.1.md`, "Texts": "Can't undo: "Standup" was changed on the server since." / "Can't undo: the calendar "Home" is read-only." / "Can't undo: one of its calendars was removed from FreeCal."; a blocked redo's begin with "Can't redo".

Release: `release-0.1.md`, "Texts"; US-146. ADRs 0027, 0020, 0021.

**Blocked by:** none

**Status:** ready-for-agent

**Effort:** M

**Version:** 0.1

- [ ] A step whose Events are as it left them is taken back whole: a creation, an edit, a reschedule, a deletion, a move, an import; Ctrl+Z, redo, Ctrl+Z again (tests through the core interface; the existing tests of what is as before stay)
- [ ] A change from the server to one Event of a step blocks it: also to another Field Group, to one Exception, a deletion, and one Event of an import; nothing is written, and the next Ctrl+Z is blocked by the same step
- [ ] A step partly in a Read-only Calendar is blocked until the mark goes; one wholly there is passed over
- [ ] A move whose other Calendar was removed is blocked, in both directions; the rest of an import into several Calendars is taken back (written by hand through the Local Store while no import makes one)
- [ ] A blocked redo likewise, with its own texts
- [ ] The check that only a sync can block is recorded in a comment here, with its test, or the other cause has an agreed text
- [ ] The toasts, with titles and Calendar names as untrusted text; component tests on the fake core
- [ ] Everything under "What goes" is gone from the core, the window, `src/i18n/en.ts` and the tests; the types and samples are regenerated; comments point to ADR 0027

## Comments

- 2026-12-31: written in session 3 of `.scratch/release-0.1-work-plan.md`.
