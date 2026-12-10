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
