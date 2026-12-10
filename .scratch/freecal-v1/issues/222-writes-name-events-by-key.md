# 222: Writes name Events by Combined Event Key

**What to build:** Since 178 an Event Row's ID is its Event Version's row ID and changes with every write (ADR 0018, "Event Versions"), yet the code in `event/` still names the Event a write replaces by that ID, and a write gives back the new one (`JournalTransaction::replace`, from 182 the Snapshot Writer's `put`). An ID held across a write goes stale and fails only when that path runs (`EventNotFound`). ADR 0018 already says every caller names an Event by its Combined Event Key, never by row ID; this ticket makes it so. Decided with the user on 2026-11-29, from the review of 178 (its decision 2).

The situations that use an ID after a write today:

- **S1, the edited Event read back:** an edit gives the window the Event or Occurrence as it is now, by loading the new row ID the step returned (`Core::edit_whole`, `Opened::load_row` in `Core::edit_occurrence`, `core/src/lib.rs`). The key can change in the edit: a move to another Calendar, an arrival under a new UID (`Loaded::write_over`, `event/scope.rs`, ticket 104), "this and following" (a new UID), an Exception whose Occurrence moves (a new recurrence ID).
- **S2, several writes to one UID in one step:** "All occurrences" (`event/scope.rs`, `all`) loads the Recurring Event and its Exceptions once, writes the Recurring Event (its ID goes stale), builds on the new ID (`became`), writes each Exception by the IDs loaded first, and keeps the new ID of the one the user edited (`carry_exceptions`).
- **S3, writes whose new ID is dropped:** Propagate (until 189), cancelling, the old Recurring Event in "this and following".

What to build:

- The Snapshot Writer's `put` and `remove` name the Event Version they replace by its Combined Event Key and find the current one themselves (recurrence IDs compared as text, ADR 0022).
- An edit step gives back the resulting Combined Event Key, and the core reads the edited Event back by it.
- `EventId` stays inside `store/` and `history/`: nothing in `event/`, `sync/` or `lib.rs` names one.

Options weighed (2026-11-29): keys (chosen); IDs guarded by the compiler (a one-use ID, or IDs that die at any write); a run-time check of the ID's age; a handle the write updates in place. Keys alone leave no stale state of either kind, a copied ID or two handles to one row, and match ADR 0018. Strongest con: each write reads its UID's Event Versions first; S2 reads them once per write. If that read ever matters, the in-place handle is the fallback, with the same callers.

Spec: "Calendar History". ADRs 0022, 0018 ("Event Versions"). Layout: "Interfaces designed twice", "The store of Event Versions"; "By phase", 222.

**Blocked by:** 182, 257

**Status:** done

**Effort:** M

- [x] `SnapshotWriter::put`/`remove` take a Combined Event Key; no `EventId` outside `store/` and `history/` (checked by `grep`)
- [x] S1: an edit that moves an Event to another Calendar, one arriving under a new UID, "this and following" and an Exception moved to another Occurrence each give back the Event as it is now (tests through the core interface; most exist and pass unchanged)
- [x] S2: "All occurrences" with Exceptions writes all in one Snapshot and gives back the edited Occurrence (test through the core interface)
- [x] A write naming a key with no current Event Version fails with `EventNotFound` (test at the Snapshot Writer)

## Comments

- 2026-11-29: From the review of 178, decided with the user. Runs after 182 so that 182 doesn't grow, and before 188 and 189, so that `server_mark` and the Incoming Sync's writer are written against keys from the start. It runs beside 184–187, which take longer, so the longest chain doesn't grow. Strongest con: 184–187 still name Events by row ID where they write, and 222 reworks those writes too.
- 2026-12-03 (with the user): runs after 257. Since 256, recurrence IDs compare as text, so the current Event Version of a key is a lookup in the Local Store (ADR 0022).
- 2026-12-09 (implementation): Started from commit bad3ffa.
- 2026-12-09 (implementation): Done. The Snapshot Writer's `create(uid, event)`, `replace(key, event)` and `delete(key)` (`history/mod.rs`) find the current Event Version by its Combined Event Key (`DatabaseTransaction::current_version`, one indexed row); scope edits give back an `Edited` holding the Combined Event Key, and `Core::edit_whole`/`edit_occurrence` read the Event back with `Core::event`. S1 is covered by the existing tests in `core/tests/recurrence_scopes.rs` and `events.rs`; S2 by `all_events_from_an_exception_writes_every_event_in_one_snapshot`; the `EventNotFound` box by `a_write_naming_a_key_without_a_current_event_version_fails` (`history/mod.rs`).
  - Decision (changed after the user's question, 2026-12-09; approved by the user, 2026-12-10): the writer's `create` and `replace` give back the Combined Event Key of the Event Version they wrote, and edits use it rather than build one; `Loaded::key_of` builds only keys of Events already loaded, for the write that names them. First the writer gave back nothing and callers built the key, but one caller (`alone`, `event/scope.rs`) built it with the loaded Event's Calendar, right only because an earlier match arm took the move to another Calendar. Test: `a_write_gives_back_the_key_of_the_event_version_it_wrote` (`history/mod.rs`). Strongest con: the writer gives back what its caller passed in, and callers that don't need it drop it (`.map(drop)`, `drop(…)`).
  - Decision, replaced on 2026-12-10 (see below): `RangeEvent` loses its row ID; `shown_events_in` (`store/sql/mod.rs`) sorts by row ID in Rust, so Occurrences at the same time keep their order. An `ORDER BY` in the query made SQLite scan every Event Version instead of using the index on the current ones' starts (ticket 178's query-plan test caught it). Strongest con: the order rests on the order of a list, not on a field a reader can see.
  - Decision (approved by the user, 2026-12-10; ticket 261 settles what an Occurrence edit gives back): `carry_exceptions` gives back the changed Exception as it is now (`Edited`), built from the fields it wrote, so `now_at` no longer reads the Local Store. Strongest con: the result is built from what was written rather than read back, so a write that changed the fields on the way (none does today) would not show.
  - Decision (with the user, 2026-12-09): `Uid::Of` went with `find_event`, and the `Uid` enum with it: `events_with_uid` (`store/sql/mod.rs`, the `Source` trait in `event/mod.rs`) takes the Calendar and the UID. First left for the next `/simplify` as a one-variant enum; done here so that the tickets before that run don't copy the shape. Strongest con: a third commit on 222 for a rename outside its scope.
  - New term (code only): `CurrentVersions` (`store/mod.rs`), the row IDs of one UID's current Event Versions, which the Sender's Sent Event Rows compare in place of `Vec<EventId>` until 192.
  - Conformance Breaches: none.
- 2026-12-10: Review of bad3ffa..f1b9c61.
  - Fixed: the rule that only the Local Store and the Calendar History name an Event Version's row ID was held by review alone ("Invariants", `CODING_STANDARDS.md`). Clippy's `disallowed-types` (`core/clippy.toml`) now refuses `EventId`, and `mod store` and `mod history` (`lib.rs`) expect the lint. A type with private fields can't hold it, as Rust's visibility can't name two sibling modules. Strongest con: code outside them can still pass along a `UidEvent`'s `id` field without naming its type. Nothing does today.
  - Fixed: "this and following" dropped the key its new Recurring Event's write gave back, and "All occurrences" took only the UID from it. Both now build the Recurring Event the Occurrences became (`became`, `event/scope.rs`) from the written key, as this ticket's first decision says. `Loaded::key_of`'s comment no longer speaks of keys "of those it becomes".
  - Fixed: the comment on `carry_exceptions` still said it returns a key. It returns the changed Occurrence as it is now. The key of each Exception is built once there, not twice.
  - Fixed: the "All occurrences" moves to another Calendar, plain (`all_events_into_another_calendar_takes_the_exceptions_along`) and into a Calendar with the UID (`a_recurring_event_moved_into_a_calendar_with_its_uid_takes_its_exceptions_to_a_new_one`), now check that the edit gives back the Occurrence as it is now (S1 box).
  - Fixed: the writer tests' `with_dentist` (`history/mod.rs`) takes the key `create` gives back instead of building one.
  - Declined: one way to drop an unused key. `drop(…)` in a match arm, `.map(drop)` in a closure's result and a bare `…?;` in a statement are each the shortest form where they stand. Strongest con: a reader sees three shapes for one act.
  - Declined: merging `Loaded::delete_all` with the deletes in `propagate_to_event_rows` (`event/mod.rs`). They are two three-line loops over different sets of Events. Strongest con: a change to how a set of Events is deleted has to be made twice.
  - Declined: "`replace` gives back a key built from its arguments, so it relies on the UID never changing". A `StoredEvent` has no UID, so `replace` takes the UID from the key it is given, and nothing can change it.
  - Recorded: `Store::server_object_of_event` (`store/`) takes a Combined Event Key in place of a row ID. This follows from the first box.
  - Already recorded, no change: `CurrentVersions` keeps row IDs in `sync/` until 192. `shown_events_in` sorts by position (decision above).
  - New terms (code only): `current_version` (`DatabaseTransaction`/`Store`, `store/sql/mod.rs`), the current Event Version a Combined Event Key names, with its row ID. `key_of` (`Loaded`, `event/mod.rs`), the Combined Event Key of one of the loaded Events. `CurrentVersions` is still waiting for approval.
  - Follow-ups: none.
  - Conformance Breaches: none.
- 2026-12-10 (with the user): Occurrences at the same time are ordered by a `WriteOrder` (`store/mod.rs`, code only, approved with the change), not by their place in a list. It replaces the decision that `shown_events_in` sorts by row ID in Rust. A `RangeEvent` carries the `WriteOrder` of its Event Version: the row ID, private, which only compares, so it can't name an Event. `Occurrence::ordered` (`event/mod.rs`) sorts by it, and `shown_events_in` no longer sorts. The query keeps no `ORDER BY`, so it still uses the index on the current Event Versions' starts. Test: `occurrences_at_the_same_time_come_in_the_order_they_were_written` (`core/tests/events.rs`). Strongest con: an Event Version's row ID leaves `store/` again, wrapped.
