# 287: The core finds an Event by its ID inside

**What to build:** The inside of ticket 271 (with 288 and 289 the others split from it), split from it on 2026-12-19 (with the user) so that each fits one session: the core loads, reads and writes Events by their Event Entry ID (`EventEntryId`, ADR 0023, "Consequences"), while its interface still names them by Combined Event Key until 271 switches the interface, the shell and the window. Nothing changes for the user.

- **Loading:** `Loaded` and `Exception` (`core/src/event/mod.rs`) carry each Event Entry's `EventEntryId`, from `UidEvent::event_entry`; `Opened` says the ID of the Event it opened.
- **Writes answer the ID:** `SnapshotWriter::create` and `replace` (`core/src/history/mod.rs`) answer the Event Entry they wrote, which `became` (`core/src/event/scope.rs`) needs for its `Loaded`. `edit_event` and `edit_occurrence` (`event/scope.rs`) answer the ID of the Event the changed Occurrence belongs to afterwards: the new Event's after a move to another Calendar, the new Exception's after "this event only" (decision 3 of 271, approved 2026-12-19). `Core`'s edit and reschedule operations pass it on.
- **Reads by ID:** `Store::made_by`, `Store::server_object_of_event` and `history::event_history` take an `EventEntryId`; `Store::event_entry_of`, the key's Event Entry through its versions ("until 271", ticket 277), goes. `RangeEvent` carries its `event_entry`, for 271's `Occurrence`.

Spec: "Core application interface". ADR 0023 ("Event Entries, Entry Versions and Version Spans", Consequences). Layout: "By phase", 287 before 271.

**Blocked by:** 277

**Status:** done

**Effort:** M

- [x] An Event's details, "made by", Server Object and History are read through its Event Entry ID, and no store read finds an Event Entry by Combined Event Key
- [x] Moving an Event answers the new Event's ID, and an Undo of the move brings back the old Event's (a test through `Core`)
- [x] Changing an Occurrence "this event only" answers the new Exception's ID; "all events" answers the Recurring Event's
- [x] The interface still names Events by Combined Event Key; `src/core/types.generated.ts` is unchanged, the IDs answered staying inside `Core` until 271

## Comments

- 2026-12-19: Started from commit 9c96d711a8e7ba1463d74f54d7413469b8724fe3.
- 2026-12-19 (`/implement-redesign`):
  - **decision, approved 2026-12-19:** the answered ID stops at `Core`'s private `edit_whole` and `edit_in_scope` (`lib.rs`); the public edit and reschedule operations drop it until 271. Strongest con: 271 changes the public signatures and the shell anyway.
  - **decision, approved 2026-12-19:** `EventEntryId` leaves `core/clippy.toml`'s `disallowed-types`; `pub(crate)` keeps it off the interface. Strongest con: Clippy no longer keeps it out of modules beyond `event/`.
  - **decision, approved 2026-12-19:** `Core::event_history` and `original_server_data` find the ID by `Opened::load`, so a deleted Event's History can't be read through the interface until 271. Switched off until 271: `of_an_exception_made_again_has_nothing_of_the_deleted_one`, `of_deleted_exceptions_is_of_the_one_current_last`, `a_move_between_calendars_ends_the_sources_history_and_starts_the_targets` (`core/tests/event_history.rs`). Strongest con: a regression in those reads goes unseen until 271.
  - **decision, approved 2026-12-19:** `Loaded.event` is `(EventEntryId, EventFields)`, not a new struct, so no new term. Strongest con: a tuple reads less clearly than named fields.
  - **decision, approved 2026-12-19:** `occurrences` finds a `RangeEvent`'s Exception by its `event_entry`, not by recurrence ID. Strongest con: beyond the ticket's ask.
  - **decision, approved 2026-12-19, with ticket 290:** box 1 is read as "What to build" and the layout plan's line say: the reads named go by ID and `event_entry_of`, which found a current or deleted Event Entry by key, goes. The Snapshot Writer's `replace` and `delete` still find the current Event they change by key (`SnapshotWriter::current`, `Store::current_version`, `history/mod.rs`), as do `Opened::load` until 271 and the Incoming Sync, which knows Events by Calendar, UID and recurrence ID. Moving `replace` and `delete` to the ID touches 24 callers, the Incoming Sync's among them, which neither this ticket nor the layout plan names. Strongest con: the box's words "no store read finds an Event Entry by Combined Event Key" aren't true to the letter; the writer's key lookup goes in ticket 290 (the Snapshot Writer changes an Event by its ID).
  - Tests: `core/src/lib.rs` `mod tests` (in-crate, the ID being `pub(crate)`): `a_move_answers_the_new_events_id_and_its_undo_the_old_ones`, `this_event_only_answers_the_new_exceptions_id`, `all_events_answers_the_recurring_events_id`; `history/mod.rs`: `a_write_gives_back_the_event_entry_it_wrote`. `cargo test -p freecal-core` and clippy green; `types.generated.ts` unchanged.
  - New terms: none. Conformance Breaches: none.
- 2026-12-19: Review of 9c96d71..aa92ecc.
  - Fixed: comments the new code made untrue. `schema.rs`'s index notes gave `entry_version_event_entry` the reason "finding an Event Entry by its key", which went with `event_entry_of`. Its readers now are the foreign key from an Entry Version to its Event Entry, when removing a Calendar deletes its Event Entries, and the Store Check. `core/clippy.toml` and the doc of `EntryVersionId` (`store/mod.rs`) said the rest of the core names an Event by its `EventEntryId`; they now add "or until tickets 290 and 271 by its Combined Event Key". `EventEntryId`'s doc said "the core finds an Event by it", and `Opened::event_entry` (`event/mod.rs`) said "the ID it is found by"; both now name the reads that go by it.
  - Fixed: the layout plan's lines for 222 (`EventEntryId` stays inside `store/` and `history/`) and 277 (`event_entry_of` until 271) carry `(changed in ticket 287: …)` notes.
  - Fixed: `Store::made_by` read the Event Entry's UID only to drop it; it now reads the Calendar alone. `RangeEvent::event_entry` gets a doc. The in-crate test clock `Fixed` is `FixedClock`.
  - Fixed (tests, `lib.rs` `mod tests`): `this_event_only_on_an_exception_answers_the_exception`, `this_event_only_into_another_calendar_answers_the_new_event`, `all_events_answers_the_occurrences_event_afterwards`. Each asserts that the edit answers the Event Entry of the Event the Occurrence belongs to afterwards.
  - Declined: box 3's "'all events' answers the Recurring Event's" read literally. When the Occurrence changed is an Exception that stays one, the edit answers the Exception's ID, as "What to build" and decision 3 of 271 say ("the ID of the Event the changed Occurrence belongs to afterwards"); the new test pins it. Strongest con: the box's words read otherwise.
  - Declined: the in-crate test doubles (`FixedClock`, `NoSignals`, `NoKeyring`) repeat `core/tests/support/mod.rs`. The tests sit in the crate because the ID is `pub(crate)`, and they can move out when 271 makes it public. Strongest con: two copies of the doubles until then.
  - Declined: `Opened::load(…)?.event_entry()` appears twice in `Core::event_history` and `original_server_data`. Both lines go when 271 names Events by ID at the interface. Strongest con: one helper would give 271 one place to change.
  - Declined: the `(String, EventEntryId)` tuple that `write_over`, `in_scope`, `became` and `alone` (`event/scope.rs`) pass. It lives inside one module, and ticket 290 reworks these writes. Strongest con: `.1` and a destructured parameter read less clearly than named fields.
  - Decisions for review: none. Follow-ups: none. New terms: none. Conformance Breaches: none.
