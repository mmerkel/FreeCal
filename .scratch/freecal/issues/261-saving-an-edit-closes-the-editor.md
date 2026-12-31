# 261: Saving an edit closes the editor, without opening the details again

**What to build:** decided with the user on 2026-12-05. After the user saves an edit, the window opens the Event's details again, on the Occurrence the core says the edit led to (`save`, `src/lib/windowDialogs.svelte.ts`, from the `recurrenceId` that `editEvent` and `editOccurrence` return). They add nothing the grid doesn't show, and cost a click to close.

- Saving an edit, of a whole Event or of an Occurrence in any scope, closes the editor; no details are open afterwards. The toast "Event changed" with its Undo stays.
- Cancelling the editor still goes back to the details it was opened from.
- If nothing else reads the Occurrence an edit returns, the core's edits stop returning it, and the step that finds it (`now_at`, `core/src/event/scope.rs`) goes with its lookup.

Spec: US-132. Layout: "By phase", P2, 261.

**Blocked by:** none

**Status:** done

**Effort:** S

- [x] Saving an edit of a single Event, and of an Occurrence for "this event", "this and following events" and "all events", leaves no dialog open (test through the window model, written first and failing)
- [x] Cancelling the editor opens the details again, as today
- [x] The toast with Undo shows after saving, as today
- [x] The Occurrence edits (`Core::edit_in_scope`, `core/src/lib.rs`) settle what they give back: nothing if nothing reads it, otherwise the Occurrence read back by its Combined Event Key, as `Core::edit_whole` does, not built from the fields written (`Edited`, `carry_exceptions`, `core/src/event/scope.rs`)

## Comments

- 2026-12-05 (with the user): the details close after an edit, always. Strongest con, accepted: a user who wants to check the result opens the Event again; the grid shows it in place.
- 2026-12-10 (with the user, from the review of 222, its decision 3): an Occurrence edit builds the Occurrence it gives back from the fields it wrote, while a whole-Event edit reads the Event back by its key. 261 settles this with the last box. Strongest con: until 261, the Occurrence edits don't read back by key, as ticket 222's "What to build" says.
- 2026-12-10 (implementation): Started from commit 1dd4a5f.
  - **Decision, for review:** the Occurrence edits keep returning the Occurrence, and `now_at` (`core/src/event/scope.rs`) stays. A drag reads what `rescheduleOccurrence` returns: open details, or an open editor, follow the moved Occurrence to its new key and recurrence ID (`WindowModel::rekey`, `src/lib/windowModel.svelte.ts`). `edit_occurrence` and `reschedule_occurrence` share `Core::edit_in_scope`, so both return it, as `edit_event` still returns the Event the window no longer reads. Strongest con: `editOccurrence` and `editEvent` return a value nothing in the window reads, and 259 still needs a step that finds where the moved Occurrence went (noted in 259).
  - The Occurrence an Occurrence edit returns is now read back from the Local Store, as `Core::edit_whole` does: `Edited` (`event/scope.rs`) holds only where the changed Occurrence is now (its Combined Event Key and recurrence ID), and `Opened::to_occurrence` (`core/src/event/mod.rs`) reads its title, time, guests and Unsent Change. Its guests were hard-coded as none before; edits of an Event with guests are refused, so nothing changes for the user. No new core test: `core/tests/recurrence_scopes.rs` checks the returned Occurrence's times, title and recurrence ID throughout, and now checks the read-back.
  - Box 3: the toast says "Event changed" as before. Toasts have no Undo button yet; 183 brings Undo back to the window.
  - Window tests changed: the tests that saving opens the details again on the key the core answers (a move to another Calendar, a rewritten recurrence ID) are deleted with the feature. New tests: saving a single Event and an Occurrence in each scope opens nothing, reads no Event and shows the toast; Cancel reopens the details (`src/lib/windowDialogs.test.ts`). Three tests in `src/App.events.test.ts` now expect no dialog after Save.
  - New terms: none.
  - Conformance Breaches: none.
- 2026-12-10 (with the user, after 3ad0d09): the decision above is reversed: nothing reads what an edit returns, so the edits stop returning it. Every dialog is modal (`Dialog.svelte`, `showModal()`), so the grid takes no press while one is open, and no shortcut acts while one is open or opens the details or the editor on an existing Event. The one gap, a drag under way when a shortcut opens a dialog, is closed in the window model. Strongest con: about 20 core tests read the returned Occurrence or Event and must read it back themselves, and a later feature that selects the Occurrence after a drag needs a lookup again. `create_event` keeps returning its Event (out of scope). Box 4 is open again for this. Left to build:
  - [x] A drop while any dialog is open is refused: `WindowDialogs.reschedule` (`src/lib/windowDialogs.svelte.ts`) rejects before asking anything, so the grid puts the Occurrence back, and moves nothing (test through the window model, written first and failing).
  - [x] `WindowModel::rekey` (`src/lib/windowModel.svelte.ts`) goes, with its call in `reschedule`. Its tests in `src/lib/windowDialogs.test.ts` go with it: the drag that rewrites the open Exception's recurrence ID (details, and editor), and the drag of another Occurrence that leaves the open key.
  - [x] `Core::edit_event`, `reschedule_event`, `edit_occurrence` and `reschedule_occurrence` (`core/src/lib.rs`) return `()`, and so do the shell commands (`src-tauri/src/main.rs`) and `CoreApi` (`src/core/CoreApi.ts`, `tauriCore.ts`, the fake core). Run `FREECAL_WRITE_TYPES=1 cargo test -p freecal-core`.
  - [x] `Edited`, `now_at`, the kept-Exception tracking in `carry_exceptions` (`core/src/event/scope.rs`) and `Opened::to_occurrence` (`core/src/event/mod.rs`, added in 3ad0d09) go. `event::edit_event`, `edit_occurrence`, `in_scope` and `alone` return `Result<()>`. `edit_whole` no longer reads the Event back.
  - [x] Core tests that read a returned value (`grep -n "let .* = core$" -A2 core/tests/recurrence_scopes.rs`, about 20 there, plus any in other test files) read it back through `Core::occurrences` or `Core::event`.
  - [x] The layout plan's 261 line says `now_at` and the returns go, and drop is refused while a dialog is open; the `(changed in ticket 261: …)` note goes. 259's 2026-12-10 comment is struck: no step needs to find where the changed Occurrence went.
- 2026-12-10 (implementation of the reversal): Started from commit 0f17e54.
  - **Decision, for review:** a drop refused because a dialog is open says nothing: `WindowDialogs.reschedule` rejects without setting `rescheduleFailure`, and the grid puts the Occurrence back, as after a cancelled Scope Prompt. It happens only when a shortcut opens a dialog during a drag, and the open dialog is why. Strongest con: the user sees the Occurrence snap back without a word.
- 2026-12-10 (with the user): the decision above, a refused drop says nothing, is approved.
  - The four edits (`Core::edit_event`, `reschedule_event`, `edit_occurrence`, `reschedule_occurrence`) return `()`, and so do the shell commands and `CoreApi`; the fake core answers them with nothing. `edit_whole` no longer reads the Event back. `Edited`, `now_at`, the kept-Exception tracking in `carry_exceptions` and `Opened::to_occurrence` are gone; `in_scope` lost its original start, which only `now_at` read. `rule::moved_start` stays: `fates` and `Opened`'s excluded dates read it (259 removes it). `FREECAL_WRITE_TYPES=1 cargo test -p freecal-core` changed no generated file: no interface type changed, only the commands' answers.
  - Window tests: the three `rekey` tests are deleted with it. New, written first and failing: a drop while details are open, and one while another drop's Scope Prompt is open, are refused before asking and move nothing (`src/lib/windowDialogs.test.ts`, "one dialog at a time").
  - Core tests that read a returned value now read it back through `Core::occurrences` (`support::on`) or `Core::event`: `recurrence_scopes.rs` and `events.rs` mostly, and one or two each in `event_versions.rs`, `recurring_events.rs`, `offline_editing.rs`, `caldav_send.rs` (its `rename` and `reschedule` helpers return nothing), `caldav_sync.rs` and `caldav_first_sync.rs`. Asserts that only compared the returned value with the one read back are gone.
  - New terms: none.
  - Conformance Breaches: none.
- 2026-12-10: Review of 1dd4a5f..74f872d.
  - Fixed: a drop while Quit sends under "Working…" was let through, as the Window Dialogs' "is anything open" (`WindowDialogs.isOpen`, `src/lib/windowDialogs.svelte.ts`) didn't count "Working…"; it does now, so the drop is refused, the shortcuts stay off and an import file picked meanwhile is let go. Test first: "a drop while Quit sends under "Working…" is refused" (`src/lib/windowDialogs.test.ts`).
  - Fixed: the grid's comment that the owner shows why it refused a drag (`CalendarGrid.svelte`) now names the refusal that says nothing.
  - Fixed: two test names promised a toast "with Undo"; toasts have no Undo until 183, so they say "says so".
  - Fixed: writing an Exception (`Loaded::write_exception`, `core/src/event/mod.rs`) returned a Combined Event Key no caller reads; it returns nothing.
  - Fixed: the doc comment of `in_scope` (`core/src/event/scope.rs`) is wrapped again.
  - Fixed: the layout plan's 221 line still said a drag's answer re-keys the Selection Key (`WindowModel::rekey`); it now says nothing re-keys it, with a `(changed in ticket 261: …)` note.
  - Declined: the Sidebar's own dialogs (adding an Account, managing Calendars) don't count toward refusing a drop. No shortcut opens them during a drag, and `WindowDialogs` doesn't hold them. Strongest con: the rule reads "any dialog", and a later shortcut that opens one would reopen the gap.
  - New terms: none.
  - Conformance Breaches: none.
