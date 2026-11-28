# 221: The window refreshes every Combined Event Key it holds

**What to build:** Two keys are equal when their recurrence IDs are, as obtained (174), so an Exception's Combined Event Key changes when an edit or a sync writes its recurrence ID in another form. The Window Model swaps the new key into the open details only (`details.combinedEventKey = event.combinedEventKey`, `src/lib/windowModel.svelte.ts:403`); the editor's key (`open.combinedEventKey`, `src/lib/windowDialogs.svelte.ts:194`) and the grid's selection go stale and lose the Event without an error. And an Occurrence crosses the core interface as a key plus its recurrence ID as a plain string (`edit_occurrence`, `reschedule_occurrence`, `exception_counts`, `delete_occurrence`, `core/src/lib.rs:879–984`), which the core reads on every call, a bad one turning into "Occurrence not found". Found by `/simplify` over 174 to 177; decided with the user on 2026-11-28, keeping 174's key as obtained (a Normal Form key would change for the whole series when the Recurring Event's zone changes).

- **Every key the window holds** is refreshed from the same answer that gives the new key: one place in the Window Model, which the details, the editor and the grid's selection read.
- **An Occurrence's recurrence ID** crosses the interface as checked as the key: read when it is deserialized, so a bad one is refused there, as a bad key is (ticket 215), and the core's calls take the read recurrence ID.

Spec: "Untrusted content". ADRs 0012. Layout: "By phase", 174; 221.

**Blocked by:** none

**Status:** ready-for-agent

**Effort:** M

- [ ] After an edit rewrites an open Exception's recurrence ID in another form, the details, the editor and the grid's selection all hold the new key (window tests through the fake core)
- [ ] The Occurrence functions of the core interface take a read recurrence ID; a bad one is refused when deserialized, with a test in the shell or the core interface's tests
- [ ] The generated types follow (`FREECAL_WRITE_TYPES=1 cargo test -p freecal-core`)

## Comments

- 2026-11-28: From the grilling on `/simplify`'s skipped items, Q6 and Q10. Runs before 183, which reworks the window for Undo. Strongest con: it changes the generated types, so core and window in one ticket.
