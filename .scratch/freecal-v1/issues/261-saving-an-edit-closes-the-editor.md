# 261: Saving an edit closes the editor, without opening the details again

**What to build:** decided with the user on 2026-12-05. After the user saves an edit, the window opens the Event's details again, on the Occurrence the core says the edit led to (`save`, `src/lib/windowDialogs.svelte.ts`, from the `recurrenceId` that `editEvent` and `editOccurrence` return). They add nothing the grid doesn't show, and cost a click to close.

- Saving an edit, of a whole Event or of an Occurrence in any scope, closes the editor; no details are open afterwards. The toast "Event changed" with its Undo stays.
- Cancelling the editor still goes back to the details it was opened from.
- If nothing else reads the Occurrence an edit returns, the core's edits stop returning it, and the step that finds it (`now_at`, `core/src/event/scope.rs`) goes with its lookup.

Spec: US-132. Layout: "By phase", P2, 261.

**Blocked by:** none

**Status:** ready-for-agent

**Effort:** S

- [ ] Saving an edit of a single Event, and of an Occurrence for "this event", "this and following events" and "all events", leaves no dialog open (test through the window model, written first and failing)
- [ ] Cancelling the editor opens the details again, as today
- [ ] The toast with Undo shows after saving, as today
- [ ] The Occurrence edits (`Core::edit_in_scope`, `core/src/lib.rs`) settle what they give back: nothing if nothing reads it, otherwise the Occurrence read back by its Combined Event Key, as `Core::edit_whole` does, not built from the fields written (`Edited`, `carry_exceptions`, `core/src/event/scope.rs`)

## Comments

- 2026-12-05 (with the user): the details close after an edit, always. Strongest con, accepted: a user who wants to check the result opens the Event again; the grid shows it in place.
- 2026-12-10 (with the user, from the review of 222, its decision 3): an Occurrence edit builds the Occurrence it gives back from the fields it wrote, while a whole-Event edit reads the Event back by its key. 261 settles this with the last box. Strongest con: until 261, the Occurrence edits don't read back by key, as ticket 222's "What to build" says.
