# 290: The Snapshot Writer changes an Event by its ID

**What to build:** From decision 6 of ticket 287 (with the user, 2026-12-19). The Snapshot Writer changes and deletes an Event by its Event Entry ID (`EventEntryId`, ADR 0023, "Consequences"), not by finding the current Event of a Combined Event Key, so that after loading, the core names an Event only by its ID. Nothing changes for the user.

- **The writer:** `SnapshotWriter::replace` and `delete` (`core/src/history/mod.rs`) take the `EventEntryId` of the Event they change, read through `Store::current_version_of`; `EventNotFound` when it names no current Event. `SnapshotWriter::current` and its key lookup go. `create` still takes a UID, as it may make a new Event Entry.
- **The callers:** the scope edits (`core/src/event/scope.rs`: `write_over`, the end of a split series, the deletes of a changing Exception) and `Loaded`'s writes (`core/src/event/mod.rs`: `write_exception`, `cancel`, the deletes of Exceptions) name each Event by the ID `Loaded` and `Exception` carry since 287. The Incoming Sync's pairing (`Paired`, `write_paired`, `exceptions_left`) carries the stored Event's ID beside its fields; it still pairs by recurrence ID, as the server knows an Event by Calendar, UID and recurrence ID. A write later in the same Snapshot names an Event by the same ID after an earlier one changed its key (a move, an Exception's recurrence ID changing form, ADR 0022).
- **What stays by key:** `Opened::load` until 271, which loads by ID; `Store::current_version` (`core/src/store/sql/mod.rs`) then has no reader in the core and goes with the later of 271 and this ticket.

Spec: none (no change for the user). ADR 0023 ("Event Entries, Entry Versions and Version Spans", Consequences). Layout: "By phase", 290.

**Blocked by:** 287

**Status:** done

**Effort:** M

- [x] `SnapshotWriter::replace` and `delete` take an `EventEntryId`, and an ID of a deleted or dropped Event is `EventNotFound` (a test in `history/mod.rs`)
- [x] No write of the Snapshot Writer finds the Event it changes by Combined Event Key, and no caller works out a key to write by (`Loaded::key_of` keeps only its readers)
- [x] The Incoming Sync replaces and deletes the stored Events it paired by their IDs; its tests pass unchanged
- [x] Nothing changes for the user; `src/core/types.generated.ts` is unchanged

## Comments

- 2026-12-20: Started from commit 8eee30a5e2f18da4ca84bedfb4f7bc57ee007cf4.
- 2026-12-20: Built. The Snapshot Writer changes and deletes an Event by its Event Entry ID, read through `Store::current_version_of`; `SnapshotWriter::current` reads by ID, and `Store::current_version`, the last read by Combined Event Key, is gone (271 was done). Each box's test:
  - box 1: `a_write_naming_an_id_without_a_current_entry_version_fails` (`history/mod.rs`): an Event deleted, one moved to another Calendar and an ID with no Event Entry, as a dropped one's, are `EventNotFound` for `replace` and `delete`, and write nothing; the writer's other tests name the Event by the ID `create` gave.
  - box 2: no caller of `replace` or `delete` works out a key: the scope edits (`Changing::stored` is the stored Event's `EventEntryId`, `write_over` and `carry_exceptions` take IDs) and `Loaded`'s writes name each Event by `Loaded`'s and `Exception`'s IDs. `Loaded::key_of` had no reader left and is gone, with `Opened::combined_event_key`. The Combined Event Key stays only inside the Snapshot Writer, where `create` finds the Event Entry an Event goes in.
  - box 3: `Paired` and `Pairing::event_left` carry the stored Event's ID beside its fields; `take`, `write_paired` and `propagate_to_events` replace and delete by it, still pairing by recurrence ID. No Incoming Sync test changed.
  - box 4: `src/core/types.generated.ts` is unchanged (the generated types' test passes with no file written).
  - Also: the Sender's test of a change made while sending (`sync/caldav/sender.rs`) and the Store's test of an `exdates` that doesn't read (`store/sql/mod.rs`) name the Event by ID; a stale doc of `exception_counts` (`event/scope.rs`, naming a `key` gone since 271) fixed.
  - Switched-off tests: none turned off or on. New terms: none. Decisions for review: none.
  - Conformance Breaches: none.
- 2026-12-20: Review of 8eee30a..ce8f10c.
  - Fixed: the Snapshot Writer had no test of its own for a write later in a Snapshot after an earlier one moved an Event; `writes_after_a_move_in_one_snapshot_name_each_event_by_its_id` (`history/mod.rs`) moves a Recurring Event to another Calendar, then moves one Exception and deletes another by their IDs, in one Snapshot (end to end it was covered by `all_events_into_another_calendar_takes_the_exceptions_along`).
  - Fixed: the Combined Event Key (`CombinedEventKey`) moved from `store/mod.rs` into `history/mod.rs`, private to the Snapshot Writer's module (and `history/versions.rs`), so "it stays inside the Snapshot Writer" is held by the compiler; its field doc "two keys name the same Event when they are equal" went with the move, as no code compares keys.
  - Fixed: `replace` builds the key only where the Event goes into another Event Entry, comparing the Calendar and whether there is a recurrence ID straight from the Event.
  - Fixed: `GLOSSARY.md`, Combined Event Key: "what finds the current Event Entry of an Occurrence inside the core" now says the Snapshot Writer finds by it the Event Entry of an Event it adds.
  - Fixed: the layout plan's 290 line said `SnapshotWriter::current` goes; its note now says it stays, reading by ID, and names the move of `CombinedEventKey`.
  - Fixed: in `a_write_naming_an_id_without_a_current_entry_version_fails`, a result named `deleted` hid the deleted Event's ID; it is `refused`.
  - Declined: the "dropped" case is an ID with no Event Entry, not one a real 90-day drop left: no drop exists yet, a drop deletes the Event Entry's row, and `AUTOINCREMENT` never gives its ID out again. Con: when the drop lands, nothing here runs it.
  - Declined: the pair of a stored Event's ID and fields (`Paired`, `Pairing::event_left`, `Target::of`) as a type of its own; each use splits it at once, and the `/simplify` after 290 reviews these shapes with 271's. Con: the tuple stays in five places.
  - Declined: `Loaded::recurring_event` and `recurring_event_entry` unwrapping the same `Option` with the same `expect`; one accessor would hand back a pair, the clump above. Con: two expects of one fact.
  - Declined: `delete_all` and `propagate_to_events` each chaining the Event's ID with its Exceptions' to delete them; two lines over different sources. Con: the shape is written twice.
  - Declined: an `EventEntryId` named `id` in some parameters and `event_entry` in others; both spellings are older than this ticket. Con: a reader meets two names.
  - Declined: `GLOSSARY.md`'s "The Sender merges the Combined Event Keys of a Calendar and UID" speaks of the concept (the Events of a Calendar and UID sent as one Server Object), not the type, and this ticket didn't change it. Con: the code no longer has a key the Sender holds.
  - Decisions for review: none. Follow-ups: none. New terms: none.
  - Conformance Breaches: none.
