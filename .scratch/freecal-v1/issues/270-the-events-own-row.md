# 270: The Event's own row: one row per Event, which Event Versions refer to

**What to build:** The first part of ADR 0023 ("Events, Event Versions and Version Spans"): each Event becomes a row of its own, with an ID that stays for its whole life, and an Event Version refers to it instead of carrying the Calendar, UID and recurrence ID. `begin` and `end` stay on `event_version` until 272. Nothing changes for the user. It comes first so that 272 can put the Version Spans on it, 188 the server's mark and 271 the window's names. Decided in the discussion of ticket 185 on 2026-12-13 (`.scratch/freecal-v1/drop-without-roots.md`); split from the first 270 on the same day, to fit one session.

- **`event`:** one row per Event in the glossary's Internals sense (one single Event, Recurring Event or Exception): `id` (`INTEGER PRIMARY KEY AUTOINCREMENT`, so a dropped Event's ID is never given out again: from 271 the window names Events by it), `calendar`, `uid`, `recurrence_id` in its one form (ADR 0022), unique together, with a partial unique index where `recurrence_id` is empty (today's `event_version_current_not_exception`). 188 adds `server_version`; the user's mark is 272's open Version Span. Event Versions and, while it stays, `unsent_change` refer to it instead of carrying the three columns; the CalDAV tables' joins go through it.
- **An Exception whose recurrence ID changes form** (its Recurring Event's start changed its zone or kind, ADR 0022), by an edit, an Undo, a redo, an import or an Incoming Sync, keeps its `event` row: the new recurrence ID (`Loaded::conform_exceptions`, `core/src/event/mod.rs`) is updated on it, and its versions and marks stay (decided 2026-12-13). Nothing makes a new Event for a changed form. A test (from the review of the design, 2026-12-13): change the Recurring Event's zone without sending it, then an Incoming Sync brings a change to the Exception under the server's old form of its recurrence ID; it is matched to the Exception's `event` row and compared as a change, not taken as a delete and a create.
- **The view `event` becomes `event_row`,** as the table takes the name; it still shows the versions whose `end` is empty until 272.
- **The IDs inside the core:** today's `EventId` (`store/mod.rs:52`), an Event Version's row ID, becomes `EventVersionId`; `EventId` is the ID of the Event's row, used inside the core only until 271.
- **The Store Check:** 179's rules naming the three columns read them through `event`.

Spec: "Calendar History"; "Local Store". ADRs 0023 ("Events, Event Versions and Version Spans", Consequences), 0022. Layout: "Tables (end state)"; "By phase", P2, 270.

**Blocked by:** 182, 274

**Status:** ready-for-agent

**Effort:** M

- [ ] The table `event`, with its unique indexes and `AUTOINCREMENT`; `event_version` and `unsent_change` refer to it and no longer carry Calendar, UID and recurrence ID; the view is `event_row`
- [ ] An Exception keeps its `event` row when its Recurring Event's start changes zone, and when that change is undone
- [ ] With that change unsent, an Incoming Sync's change to the Exception in the server's old form is matched to the same `event` row
- [ ] `EventVersionId` for an Event Version's row ID, `EventId` for the Event's
- [ ] The existing tests pass, rewritten only where they name the old columns

## Comments

- 2026-12-13 (with the user): code-only names approved: `EventId`, the ID of the Event's row in `event`, and `EventVersionId`, an Event Version's row ID (today's `EventId`). `incoming_version` renamed `incoming_event_version`.
