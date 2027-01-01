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

**Status:** done

**Effort:** M

**Version:** 0.1

- [x] A step whose Events are as it left them is taken back whole: a creation, an edit, a reschedule, a deletion, a move, an import; Ctrl+Z, redo, Ctrl+Z again (tests through the core interface; the existing tests of what is as before stay)
- [x] A change from the server to one Event of a step blocks it: also to another Field Group, to one Exception, a deletion, and one Event of an import; nothing is written, and the next Ctrl+Z is blocked by the same step
- [x] A step partly in a Read-only Calendar is blocked until the mark goes; one wholly there is passed over
- [x] A move whose other Calendar was removed is blocked, in both directions; the rest of an import into several Calendars is taken back (written by hand through the Local Store while no import makes one)
- [x] A blocked redo likewise, with its own texts
- [x] The check that only a sync can block is recorded in a comment here, with its test, or the other cause has an agreed text
- [x] The toasts, with titles and Calendar names as untrusted text; component tests on the fake core
- [x] Everything under "What goes" is gone from the core, the window, `src/i18n/en.ts` and the tests; the types and samples are regenerated; comments point to ADR 0027

## Comments

- 2026-12-31: written in session 3 of `.scratch/release-0.1-work-plan.md`.
- 2026-12-31: Started from commit 8d6dc6f.
  - Builds on: none.
  - Built: a step is taken back whole or blocked (`take_back_next`, `core/src/history/undo.rs`); `Core::ctrl_z` and `Core::redo` answer with an `UndoReply` alone, no longer with none; the window shows a blocked step as a toast that stays, and the toast's "Redo" calls the redo itself. Everything under "What goes" is deleted.
  - **Is a sync the only cause? Yes, in the order of the Snapshots, not in that of `made_at`.** By `made_at`, a clock set back between two changes put the older one first, which the user's own later change then blocked. In the line's order it holds: an Undo brings back the very Entry Versions, so after taking back everything newer an Event is as the step left it. A step is passed over only if all its Events are in Read-only Calendars and taken back only if none is, so one taken back past another shares no Event with it, also once the mark goes; a blocked step stops everything older. A removed Calendar takes its Events out of every step alike. Redo takes the Undos newest first and ends with the user's next change. So a block with no sync since the step stops FreeCal (`changed_by_a_sync`). Tests (`core/tests/undo.rs`): `without_a_sync_no_event_blocks`, with walks of random changes, Undos, redos and read-only marks and one with the clock set back; `steps_passed_over_are_taken_back_later_and_redone`.
  - 1, decision, for review: Ctrl+Z and redo find their step by Snapshot ID here, not first in 312, as the check above needs it. Alternative: leave it to 312 and stop FreeCal, or show a wrong text, after a clock set back. Con: part of 312's work is done outside it; its box for the order stays, with a test here already.
  - 2, decision, for review: a move with one Calendar removed and the other Read-only is blocked by the removed one, not passed over, as ADR 0027 says such a move stays blocked for good. Alternative: pass over it while the mark is there. Con: the user can't get past it to older steps by the mark.
  - 3, decision, for review: of the Calendars' reasons the removed one comes first, as nothing ends it; of several Read-only Calendars the first by name is named. Con: after removing that mark the next Ctrl+Z may name another.
  - 4, decision, for review: four error codes only the deleted Undo gave are deleted with their texts (`snapshotNotFound`, `snapshotTakenBack`, `undoChangesNothing`, `undoUidNotChanged`), and the Local Store's search for a second version of an Occurrence. Con: 314 may need some of them again.
  - 5, decision, for review: the toast's texts for a change on the server taken back ("Undone in …", "also on the server") stay, though no Undo takes back a sync in 0.1, as "What goes" doesn't name them. Alternative: delete them. Con: code nothing reaches until a later ticket takes back a sync's change.
  - 6, decision, for review: the column `undo_over_later_change` stays at 0 until 312 drops it. Con: one column without a meaning in between.
  - Tests of what is gone for good are deleted: asking first, taking back a sync, an Undo limited to one Event. None is switched off.
  - New term (code only): **BlockedReason** (new term), why a step can't be taken back (`core/src/history/undo.rs`). `UndoReply` was there before.
  - Not run in the real window; the toasts are tested by component tests on the fake core.
  - Conformance Breaches: none.
- 2026-12-31: Review of 8d6dc6f..9fd6487.
  - Fixed: the check that only a sync can block was tested with single Events alone. A second walk covers Recurring Events with Exceptions in every scope, imports, deletions of one Occurrence, read-only marks and a Calendar deleted on the way (`whatever_the_user_does_with_recurring_events_imports_and_a_deleted_calendar`, `core/tests/undo.rs`); it found no block by the user's own changes.
  - Fixed: passing over a Calendar the server refuses changes to has a test, for Ctrl+Z and redo.
  - Fixed: `changed_by_a_sync` read as a question and is now `assert_changed_by_a_sync`; the module's comment claimed it holds more than it checks (where a sync changed the Event too, a wrong block by the user's own change is told as the server's).
  - Fixed: `Undone.undo`, the Undo's own Snapshot, had no reader left once the toast's "Redo" called `Core::redo`; it is gone, the types and samples regenerated.
  - Fixed: comments that pointed to ADR 0020 for what ADR 0027 now says (`UserAction::MovedBetweenCalendars`, `core/src/store/`, `core/src/event/mod.rs`, `core/tests/entry_versions.rs`), one on `undo_over_later_change` saying "always", one in `core/tests/caldav_sync.rs` on undoing a sync's changes, and the window's on the toast's "Redo" (below).
  - Declined: the toast's "Redo" redoes an older Undo if the Calendar of the one it names is marked read-only while the toast shows. The ticket has it call the redo itself, and the redo's own toast names what it did; the comment says so now. Con: for some seconds the button may do another thing than the toast names.
  - Declined: an edit saved over a deletion (`StaleChoice::SaveMine`) into another Calendar is recorded as a move though it has one Calendar, so its Undo would be blocked as if a Calendar had been removed. The window never sends that choice, and 330 deletes it. Con: the core is wrong until then.
  - Declined: `OnConflict::Win(Side::Theirs)` has no caller outside tests; 330 deletes `OnConflict`.
  - Declined here, handed to 187 as a box: the one test of an Undo writing an Event with guests was deleted with the Undo of a sync, though the rule stays (`core/src/read_only.rs`, with its unit test). The step that shows it for good is an import, whose Event has guests once it is sent; today an import drops them, until 186 stores the Unimplemented Fields and 187 sends them. Con: until 187 no test runs the rule through the core interface.
  - Declined: after a Calendar is removed with the user's newest change, redo reaches the Undos from before that change. The change is gone with its Calendar, so nothing newer is contradicted. Con: a "Redo" the user no longer expects.
  - Declined: why the "only a sync" check is an assertion and tests: which Snapshots stand in a step's way depends on the whole line, which no type, `CHECK` or lint sees. Con: a mistake shows only when FreeCal stops.
  - Declined: "step" also means one write in the Snapshot Writer's comments (`core/src/history/mod.rs`); the glossary's "Undo" uses it as here. Con: two meanings in one module.
  - For review: the decisions 1 to 6 above stay open; this review adds none. For 5, the window's code for a change on the server taken back (`src/lib/undoTexts.ts`) belongs to its texts.
  - Stop test: no decision stops the run, and none is a near miss. 312 builds on 1, but its own text asks for that order; on 6 too, whose column it drops. No other ticket of the part builds on 2 to 5.
  - Follow-up tickets: none.
  - New terms, for the user: glossary: **step** (new term), the one earlier Snapshot an Undo or redo takes back; **blocked** (new term), of a step that can't be taken back now, so that nothing is written and it stays the next one; **passed over** (new term), of a step skipped while its every Event is in a Read-only Calendar. Code only: **BlockedReason** (above), and the functions `take_back_next`, `assert_changed_by_a_sync`, `title_of` and `as_before` (new terms, `core/src/history/undo.rs`); from before this ticket and not found approved, `ChangedIn` and `Undos`.
  - Conformance Breaches: none.
- 2027-01-01, the user, on decisions 1 to 5: OK as built. 6 is settled, as 312 dropped the column. The code-only terms are approved, `ChangedIn` included. **step**, **blocked** and **passed over** are approved in meaning; the user suggests a prefix "Undo", so their names are still open.
- 2027-01-01, the user, on the terms: **Undo Step**, in `GLOSSARY.md`, which explains "blocked" and "passed over" too.
