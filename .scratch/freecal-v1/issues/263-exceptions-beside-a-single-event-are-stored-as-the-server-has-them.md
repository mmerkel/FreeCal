# 263: Exceptions beside an Event that doesn't repeat are stored as the server has them

**What to build:** decided with the user on 2026-12-08 (grilling on broken server shapes; ADR 0022). Some servers hold a resource whose Event doesn't repeat, with Exceptions of the same UID beside it, which RFC 5545 doesn't allow. Today the CalDAV reader makes it an Ignored Resource (`Holds::ExceptionsOfASingleEvent`, `core/src/sync/caldav/mod.rs:101`; `Ignored::ExceptionsOfASingleEvent`, `incoming.rs:194`), so the user doesn't see Events every other client shows in some form.

- An Incoming Sync stores such a resource as the server has it: its Event that doesn't repeat, and each Exception, which has no Recurring Event and so is an Event of its own (GLOSSARY.md, "Recurring Event"), as an Exception whose Recurring Event is absent already is (`Loaded::recurring`, `core/src/event/mod.rs`). Its recurrence ID takes the form for an Exception without its Recurring Event (ADR 0022).
- `Holds::ExceptionsOfASingleEvent` and `Ignored::ExceptionsOfASingleEvent` go, with their Log text and tests.
- FreeCal never writes to the server to repair it. An Outgoing Sync of a change to any of its Events sends the resource with all of them, built from the Event Versions of the UID as every resource is after 187.
- Deleting the Event that doesn't repeat writes the resource back with its Exceptions alone; deleting the last Event deletes the resource.
- Making that Event repeat counts all its Exceptions with those whose Occurrence goes, so the user removes them or keeps them as single Events (258); no recurrence ID changes its form.
- Every path that loads the UID's Events works with this shape: `Loaded::recurring_event` (`core/src/event/mod.rs:329`) panics where the Event isn't there and must not be reached for an Exception of this shape; edits, deletion, Undo, the Server Event Merge and the Store Check are checked for it.
- An import keeps splitting such a file into single Events with derived UIDs (`ImportedEvent::single_beside`, `core/src/import/mod.rs`), as decided before: a file is FreeCal's to store, a server's resource isn't.
- No text in the details dialog says what these Events are (decided 2026-12-08).

Spec: "Recurrence"; "Untrusted content". ADR 0019, ADR 0021, ADR 0022. Layout: "By phase", P2, 263.

**Blocked by:** 258, 187

**Status:** ready-for-agent

**Effort:** M

- [ ] An Incoming Sync of a resource with an Event that doesn't repeat and two Exceptions shows three Events, at their own times, and records no Ignored Resource (test through the core interface, written first and failing)
- [ ] Changing the title of one of the Exceptions sends the resource with all three, and changes neither of the others
- [ ] Deleting the Event that doesn't repeat sends the resource with the two Exceptions alone; deleting all three deletes the resource
- [ ] Making the Event repeat asks about both Exceptions as ones whose Occurrence goes; kept, each is a single Event with a new UID
- [ ] Opening, editing, deleting and undoing each of the three never panics, and the Store Check passes after each
- [ ] A fetch of the same resource again with the same content is no change

## Comments

- 2026-12-08 (with the user): replaces the repair at read with a Pending Repair (Q33 of the grilling); the import keeps splitting (Q34). Strongest con, accepted: other clients may keep showing the resource otherwise, as FreeCal never repairs it. The rule for making the Event repeat is the agent's proposal from writing this ticket, following 258.
