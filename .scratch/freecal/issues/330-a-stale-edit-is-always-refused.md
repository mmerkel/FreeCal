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

**Status:** ready-for-agent

**Effort:** M

**Version:** 0.1

- [ ] `edit_event` and `reschedule_event` refuse a change to an Event changed or deleted since the read, also where the two changed different Field Groups, writing nothing; an Undo that brings back what was read makes the read current again (`core/tests/stale_edits.rs` rewritten, `stale_reads.rs`)
- [ ] The code under "What goes in the core" and `OnConflict` are gone; the types and samples are regenerated
- [ ] The notice appears and Save is disabled as soon as a sync changes or deletes the open Event, without a Save; not for a change to another Event, nor in an editor for a new Event (a core test of the call, component tests on the fake core)
- [ ] The editor's notice: the draft can be edited and copied, Save is disabled, Cancel closes at once (component tests), from Save and from the scope question
- [ ] A stale drag, resize and delete show the toast and leave the grid as stored (component tests)
- [ ] The old texts for `changedSinceRead` and for one deleted meanwhile are gone from `src/i18n/en.ts`; titles are shown as untrusted text
- [ ] One look in the real window (`run-freecal`)

## Comments

- 2026-12-31: written in session 3 of `.scratch/release-0.1-work-plan.md`.
- 2026-12-31: the user wants the notice as soon as the change arrives, not only at Save; written in above.
- 2026-12-31: the user approved the name `Core::is_read_current` (code only). The call may go again with 322 (its comment of today).
