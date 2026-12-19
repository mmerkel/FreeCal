# 290: The Snapshot Writer changes an Event by its ID

**What to build:** From decision 6 of ticket 287 (with the user, 2026-12-19). The Snapshot Writer changes and deletes an Event by its Event Entry ID (`EventEntryId`, ADR 0023, "Consequences"), not by finding the current Event of a Combined Event Key, so that after loading, the core names an Event only by its ID. Nothing changes for the user.

- **The writer:** `SnapshotWriter::replace` and `delete` (`core/src/history/mod.rs`) take the `EventEntryId` of the Event they change, read through `Store::current_version_of`; `EventNotFound` when it names no current Event. `SnapshotWriter::current` and its key lookup go. `create` still takes a UID, as it may make a new Event Entry.
- **The callers:** the scope edits (`core/src/event/scope.rs`: `write_over`, the end of a split series, the deletes of a changing Exception) and `Loaded`'s writes (`core/src/event/mod.rs`: `write_exception`, `cancel`, the deletes of Exceptions) name each Event by the ID `Loaded` and `Exception` carry since 287. The Incoming Sync's pairing (`Paired`, `write_paired`, `exceptions_left`) carries the stored Event's ID beside its fields; it still pairs by recurrence ID, as the server knows an Event by Calendar, UID and recurrence ID. A write later in the same Snapshot names an Event by the same ID after an earlier one changed its key (a move, an Exception's recurrence ID changing form, ADR 0022).
- **What stays by key:** `Opened::load` until 271, which loads by ID; `Store::current_version` (`core/src/store/sql/mod.rs`) then has no reader in the core and goes with the later of 271 and this ticket.

Spec: none (no change for the user). ADR 0023 ("Event Entries, Entry Versions and Version Spans", Consequences). Layout: "By phase", 290.

**Blocked by:** 287

**Status:** ready-for-agent

**Effort:** M

- [ ] `SnapshotWriter::replace` and `delete` take an `EventEntryId`, and an ID of a deleted or dropped Event is `EventNotFound` (a test in `history/mod.rs`)
- [ ] No write of the Snapshot Writer finds the Event it changes by Combined Event Key, and no caller works out a key to write by (`Loaded::key_of` keeps only its readers)
- [ ] The Incoming Sync replaces and deletes the stored Events it paired by their IDs; its tests pass unchanged
- [ ] Nothing changes for the user; `src/core/types.generated.ts` is unchanged
