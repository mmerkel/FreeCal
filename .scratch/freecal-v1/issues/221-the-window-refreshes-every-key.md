# 221: The window refreshes every Combined Event Key it holds

**What to build:** A recurrence ID has one stored form, given by the start of its UID's Event that isn't an Exception (ADR 0022, 256), and two keys are equal when their recurrence IDs' texts are. So an Exception's Combined Event Key changes when that start changes its zone or kind, as its Exceptions are put into the new form (`Loaded::conform_exceptions`, `core/src/event/mod.rs`, 259), by an edit, an Undo, an import or an Incoming Sync. The Window Model swaps the new key into the open details only (`details.combinedEventKey = event.combinedEventKey`, `src/lib/windowModel.svelte.ts:403`); the editor's key (`open.combinedEventKey`, `src/lib/windowDialogs.svelte.ts:194`) and the grid's selection go stale and lose the Event without an error. And an Occurrence crosses the core interface as a key plus its recurrence ID as a plain string (`edit_occurrence`, `reschedule_occurrence`, `exception_counts`, `delete_occurrence`, `core/src/lib.rs:879–984`), which the core reads on every call, a bad one turning into "Occurrence not found". Found by `/simplify` over 174 to 177; decided with the user on 2026-11-28, keeping 174's key as obtained (a Normal Form key would change for the whole series when the Recurring Event's zone changes).

- **Every key the window holds** is refreshed from the same answer that gives the new key: one place in the Window Model, which the details, the editor and the grid's selection read.
- **An Occurrence's recurrence ID** crosses the interface as checked as the key: read when it is deserialized, so a bad one is refused there, as a bad key is (ticket 215), and the core's calls take the read recurrence ID.
- **One rule for both:** `RecurrenceId::from_window` (`core/src/event/recurrence_id.rs`) and `Loaded::named` (`core/src/event/mod.rs`), which read the window's text leniently and put it into the current start's form, go. The Occurrence functions compare the read recurrence ID with the stored ones as it is, as a key's is compared; one in another form than its start gives names no Occurrence (`OccurrenceNotFound`), as a stale key does. Added 2026-12-09 from the discussion of the third P2 `/simplify`.

Spec: "Untrusted content". ADRs 0012, 0022. Layout: "By phase", 174; 221.

**Blocked by:** none

**Status:** ready-for-agent

**Effort:** M

- [ ] After an edit rewrites an open Exception's recurrence ID in another form, the details, the editor and the grid's selection all hold the new key (window tests through the fake core)
- [ ] The Occurrence functions of the core interface take a read recurrence ID; a bad one is refused when deserialized, with a test in the shell or the core interface's tests
- [ ] An Occurrence's recurrence ID in a readable form other than the stored one (another zone for the same instant) is refused with `OccurrenceNotFound`; `from_window` and `Loaded::named` are gone
- [ ] The generated types follow (`FREECAL_WRITE_TYPES=1 cargo test -p freecal-core`)

## Comments

- 2026-11-28: From the grilling on `/simplify`'s skipped items, Q6 and Q10. Runs before 183, which reworks the window for Undo. Strongest con: it changes the generated types, so core and window in one ticket.
- 2026-12-09 (with the user, from the third P2 `/simplify`): the opening rewritten for one stored form (256, 257); the 2026-11-28 comment above keeps the earlier reasoning. The window's recurrence ID is compared as it is, not put into the current start's form. Strongest con, accepted: a sync that changes the start's zone while the editor is open makes saving fail with "Occurrence not found" until the window has refreshed its keys, where `from_window` found the Occurrence by its instant; a stale key fails so already.
