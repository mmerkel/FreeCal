# 287: The core finds an Event by its ID inside

**What to build:** The inside of ticket 271 (with 288 and 289 the others split from it), split from it on 2026-12-19 (with the user) so that each fits one session: the core loads, reads and writes Events by their Event Entry ID (`EventEntryId`, ADR 0023, "Consequences"), while its interface still names them by Combined Event Key until 271 switches the interface, the shell and the window. Nothing changes for the user.

- **Loading:** `Loaded` and `Exception` (`core/src/event/mod.rs`) carry each Event Entry's `EventEntryId`, from `UidEvent::event_entry`; `Opened` says the ID of the Event it opened.
- **Writes answer the ID:** `SnapshotWriter::create` and `replace` (`core/src/history/mod.rs`) answer the Event Entry they wrote, which `became` (`core/src/event/scope.rs`) needs for its `Loaded`. `edit_event` and `edit_occurrence` (`event/scope.rs`) answer the ID of the Event the changed Occurrence belongs to afterwards: the new Event's after a move to another Calendar, the new Exception's after "this event only" (decision 3 of 271, approved 2026-12-19). `Core`'s edit and reschedule operations pass it on.
- **Reads by ID:** `Store::made_by`, `Store::server_object_of_event` and `history::event_history` take an `EventEntryId`; `Store::event_entry_of`, the key's Event Entry through its versions ("until 271", ticket 277), goes. `RangeEvent` carries its `event_entry`, for 271's `Occurrence`.

Spec: "Core application interface". ADR 0023 ("Event Entries, Entry Versions and Version Spans", Consequences). Layout: "By phase", 287 before 271.

**Blocked by:** 277

**Status:** ready-for-agent

**Effort:** M

- [ ] An Event's details, "made by", Server Object and History are read through its Event Entry ID, and no store read finds an Event Entry by Combined Event Key
- [ ] Moving an Event answers the new Event's ID, and an Undo of the move brings back the old Event's (a test through `Core`)
- [ ] Changing an Occurrence "this event only" answers the new Exception's ID; "all events" answers the Recurring Event's
- [ ] The interface still names Events by Combined Event Key; `src/core/types.generated.ts` is unchanged, the IDs answered staying inside `Core` until 271
