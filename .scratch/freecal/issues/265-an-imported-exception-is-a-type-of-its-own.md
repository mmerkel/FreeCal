# 265: An Exception from a file or a server is a type of its own

> After 361, read this with its last comment: `ImportedEvent` has no `exceptions` any more, and only the separate types are left to build.

**What to build:** from the discussion of the third P2 `/simplify` (on `2c8fc00..b7ee055`), with the user on 2026-12-09. One type, `ImportedEvent` (`core/src/import/mod.rs`), stands for an Event that isn't an Exception (no recurrence ID, its Exceptions in `exceptions`), for an Exception of a Recurring Event in the same text (a recurrence ID, no `exceptions`), and for an Exception without its Recurring Event (the same). Only comments and runtime branches hold those rules:

- `Loaded::take` (`core/src/event/mod.rs`) writes an incoming Event and its `exceptions`, one level deep. Exceptions nested in an Exception would be lost without a word (ADR 0021).
- Only the reader's split into `ReadFile.events` and `ReadFile.exceptions` (`core/src/ical/read/mod.rs`) ensures that every Exception has a recurrence ID. `ImportedEvent::single_beside` passes one without a recurrence ID through unchanged.
- The import's `run` chooses between `take`, `take_exception` and "beside an Event that doesn't repeat" by `event_entry.recurrence_id` at runtime.

What changes:

- `ImportedFields`: what an Event that isn't an Exception and an Exception from a file or a server share: its UID, title, schedule, `SEQUENCE`, Unimplemented Fields and the rest, as `EventFields` is for a stored one.
- `ImportedException`: an Exception from a file or a server, with `ImportedFields` and a recurrence ID that isn't optional, an `ObtainedRecurrenceId` (264). It has no Exceptions of its own.
- `ImportedEvent` holds `ImportedFields` and `exceptions: Vec<ImportedException>`, and no recurrence ID.
- `ReadFile.exceptions` is a `Vec<ImportedException>`. `single_beside(self, beside) -> ImportedEvent` takes an `ImportedException`, so the type shows that it stops being one.
- The import keeps the Exceptions without their Recurring Event apart from the Events (e.g. `ImportPreview.alone: Vec<ImportedException>`), and `run` writes each list by its own step: `take` for an `ImportedEvent`, `take_exception` or `single_beside` then `take` for an `ImportedException`. No branch on a recurrence ID is left.
- The pairing (`Loaded::pair`, `latest`, `fields_over`, `event/mod.rs`) takes Events and Exceptions together through one view of both, `(Option<&ObtainedRecurrenceId>, &ImportedFields)`. The CalDAV reader (`sync/caldav/mod.rs`, `sync/caldav/incoming.rs`) and `moved_with` (`event/mod.rs`, if 259 has left it) use the two types too.

Strongest con, accepted: the pairing and `latest` see Events and Exceptions alike, so the split shows there as one adapter, and every place that takes an `ImportedEvent` today has to say which of the two it means.

Spec: "Recurrence"; "Untrusted content". ADR 0021, ADR 0022. Layout: "By phase", P2, 265.

**Blocked by:** 264

**Status:** ready-for-agent

**Effort:** M

**Version:** 0.2

- [ ] An `ImportedException` without a recurrence ID and an `ImportedEvent` with one don't compile (`compile_fail` doctests)
- [ ] `run` (`import/mod.rs`) has no `match` on a recurrence ID; an import of a Recurring Event with Exceptions, of Exceptions without their Recurring Event, and of an Exception beside a stored Event that doesn't repeat keep passing their tests unchanged
- [ ] An Incoming Sync of a resource with a Recurring Event and its Exceptions keeps passing its tests unchanged

## Comments

- 2026-12-09: the user approved `ImportedException` and `ImportedFields` (code only).
- 2027-01-02, with the user (architecture review before part C): into 0.2, before 210, which gets this as a blocker so that Google's reader is written with the final types. 361 already makes the reader's Events of a UID flat and moves versions, form and split into `SettledUid`. What is left: `ImportedFields`, `ImportedException` with its `ObtainedRecurrenceId`, and `SettledUid` taking the two types; `ImportedEvent` gets no list of Exceptions.
