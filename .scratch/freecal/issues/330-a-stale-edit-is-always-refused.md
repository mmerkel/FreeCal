# 330: A Stale Edit is always refused

**What to build:** A change made on a read that is no longer current is refused, never combined and never saved over the later change (ADR 0027). The check that notices it stays (`Opened::find_as_read`, `core/src/event/mod.rs`); the code that combines is deleted, not switched off (tag `design/before-0.1` keeps it).

- **The core:** `Core::edit_event` and `Core::reschedule_event` (`core/src/lib.rs`) refuse a Stale Edit as the changes in a scope and the deletes already do, with `CoreError::ChangedSinceRead`, writing nothing. They answer the Event Entry's ID alone.
- **What goes in the core:** `StaleChoice` ("Save mine anyway"), `SavedEdit::combined_with`, `Stale` and `created_again` (`core/src/event/scope.rs`), and the Field Groups in `Meanwhile::Changed` (`core/src/error.rs`), which no text names.
- **The comparison stays** (`compare_event`, `core/src/comparison/mod.rs`), as 189 needs it. Its parameter for who wins a Conflict (`OnConflict`) has no user left after this ticket and 329, and goes.
- **The editor:** once the Event it was opened on changes, by a sync or otherwise, it stays open and shows a notice at once: ""Standup" was changed meanwhile, so it can't be saved. Copy what you need, then cancel." The draft stays editable and selectable, only Save is disabled, and Cancel closes without asking "Discard changes?", as the notice already says what is lost. The same notice for an Event deleted meanwhile, and for a refusal in the scope question, which closes. The title is the one the editor was opened with.
- **A drag, a resize or a delete** on a read that is no longer current: the toast ""Standup" was changed meanwhile. Please try again.", which stays, and the drag snaps back. The same for a refusal while the scope question is open.
- **How the editor learns of it:** on "Occurrences changed" and "Calendars changed", where the open details are read again today (`#onSignal`, `src/lib/windowModel.svelte.ts`), the window asks the core whether the editor's Occurrence Reference is still current: a new read-only call, `Core::is_read_current`, that judges by `Opened::find_as_read`, so that the notice and Save can't disagree. A change to another Event brings no notice. An editor for a new Event asks nothing. If the question fails, the failure is shown as a failed read of the details is; Save still checks.
- **A refused Save brings the same notice,** as the core's check at Save stays the one that decides. It is needed where the change comes just before Save, and where "this and following" or "all events" would write an Exception that changed meanwhile, which the editor's own Occurrence doesn't show: the scope is only chosen at Save.
- **Once shown, the notice stays** until Cancel.

Release: `release-0.1.md`, "Texts"; replaces US-156 for 0.1. ADRs 0027, 0020 (the Occurrence Reference), 0021.

**Blocked by:** 329

**Status:** done

**Effort:** M

**Version:** 0.1

- [x] `edit_event` and `reschedule_event` refuse a change to an Event changed or deleted since the read, also where the two changed different Field Groups, writing nothing; an Undo that brings back what was read makes the read current again (`core/tests/stale_edits.rs` rewritten, `stale_reads.rs`)
- [x] The code under "What goes in the core" and `OnConflict` are gone; the types and samples are regenerated
- [x] The notice appears and Save is disabled as soon as a sync changes or deletes the open Event, without a Save; not for a change to another Event, nor in an editor for a new Event (a core test of the call, component tests on the fake core)
- [x] The editor's notice: the draft can be edited and copied, Save is disabled, Cancel closes at once (component tests), from Save and from the scope question
- [x] A stale drag, resize and delete show the toast and leave the grid as stored (component tests)
- [x] The old texts for `changedSinceRead` and for one deleted meanwhile are gone from `src/i18n/en.ts`; titles are shown as untrusted text
- [x] One look in the real window (`run-freecal`)

## Comments

- 2026-12-31: written in session 3 of `.scratch/release-0.1-work-plan.md`.
- 2026-12-31: the user wants the notice as soon as the change arrives, not only at Save; written in above.
- 2026-12-31: the user approved the name `Core::is_read_current` (code only). The call may go again with 322 (its comment of today).
- 2026-12-31: Started from commit 962c04ee7ec034c2f49ac47f669adf90da41bff1.
  - Builds on: none.
  - Built: the core refuses every Stale Edit, writing nothing, and `Core::edit_event` and `Core::reschedule_event` answer the Event Entry's ID alone. `Core::is_read_current` judges by `Opened::find_as_read`, the check at Save. The window asks it for the open editor on both Signals; the editor then shows the notice with Save disabled. A stale drag, resize or delete shows the toast that stays. Everything under "What goes in the core" and `OnConflict` is deleted.
  - The rule "a Stale Edit is refused" and the places that hold it: writers: `event::edit_event` (an edit, a move, a drag, a resize of an Event of the kind single), the changes and deletes in a scope and the delete of an Event, all through `Opened::find_as_read`, and `Loaded::check_as_read` for the wider scopes; readers: the counts of the Scope Prompt and `Core::is_read_current`, the same check; Undo: writes no Stale Edit, and one that brings back what was read makes the read current again (tested); Store Check: nothing, as no stored state shows it; window: `src/lib/windowDialogs.svelte.ts`. `compare_event` has no caller outside its tests until 189.
  - 1, decision, for review: the editor asks once when it opens too, not only on the Signals, so that a change between the read of the details and the opening isn't missed. Alternative: leave it to Save. Con: one more read at each opening.
  - 2, decision, for review: a change arriving while the Scope Prompt or "Discard changes?" is open over the editor closes that question and shows the notice. Alternative: leave it open and refuse at its answer. Con: a dialog vanishes under the user's pointer.
  - 3, decision, for review: a refused delete closes the open details, as the toast can't be reached beneath a dialog. Alternative: keep them open, read again. Con: "Please try again" costs a click more.
  - 4, decision, for review: Cancel returns to the details, as Cancel does today, now with the later change; where the Event is gone the details are closed. Alternative: back to the grid. Con: "closes" may be read as closing both.
  - 5, decision, for review: an Event the core no longer finds (`eventNotFound`, for instance as its Calendar was removed) counts as changed meanwhile, in `Core::is_read_current` and in the window. Con: "changed" is said of an Event that is gone, as the ticket has it for a deleted one.
  - 6, decision, for review: the window stops asking before it writes its own Save, as the Signal of that very change would otherwise bring the notice; a Save that fails for another reason starts it again. Alternative: compare Snapshots. Con: a change from a sync during the write is told only by the core's refusal.
  - 7, decision, for review: `changedSinceRead` has no words among the error texts, as only the notice and the toast tell it; the type excludes it there. Con: were it passed there past the type, the user would see no proper text.
  - 8, decision, for review: the grid hands the title along with a drag or a resize, for the toast. Con: one parameter more that only a failure needs.
  - 9, decision, for review: the Field Groups are no longer part of the core interface, as nothing outside the comparison names them. Con: 189 may have to publish them again.
  - `GLOSSARY.md`, "Stale Edit", still describes combining: it is the target for 1.0, and `release-0.1.md` takes precedence for 0.1. Not changed.
  - Looked at in the real window: with a CalDAV server, an Event open in the editor with a typed title got a location on the server; at the next regular sync the notice appeared without a Save, wholly visible, the draft kept, Save disabled, and Cancel went to the details with the new location at once. The Calendar's mark as Read-only was taken off in the Local Store by hand, not through its menu. The toast and the Scope Prompt were not looked at there; component tests cover them.
  - No test is switched off. Tests of combining and of saving over a deletion are deleted or rewritten as refusals.
  - New terms (code only), in the window: **WatchedRead**, **watchRead**, **unwatchRead** (new terms), the open editor's read the window asks the core about (`src/lib/windowModel.svelte.ts`); **Editing**, **isStale**, **changedMeanwhile** (new terms), what the editor was opened on, whether an error is the refusal of a Stale Edit, and the notice (`src/lib/windowDialogs.svelte.ts`); **WordedCode** (new term), the error codes that have a text (`src/i18n/index.ts`).
  - Conformance Breaches: none.
