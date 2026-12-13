# 270: The Event's own row: one row per Event, which Event Versions refer to

**What to build:** The first part of ADR 0023 ("Events, Event Versions and Version Spans"): each Event becomes a row of its own, with an ID that stays for its whole life, and an Event Version refers to it instead of carrying the Calendar, UID and recurrence ID. `begin` and `end` stay on `event_version` until 272. Nothing changes for the user. It comes first so that 272 can put the Version Spans on it, 188 the server's mark and 271 the window's names. Decided in the discussion of ticket 185 on 2026-12-13 (`.scratch/freecal-v1/drop-without-roots.md`); split from the first 270 on the same day, to fit one session.

- **`event`:** one row per Event in the glossary's Internals sense (one single Event, Recurring Event or Exception): `id` (`INTEGER PRIMARY KEY AUTOINCREMENT`, so a dropped Event's ID is never given out again: from 271 the window names Events by it), `calendar`, `uid`, `recurrence_id` in its one form (ADR 0022), unique together, with a partial unique index where `recurrence_id` is empty (today's `event_version_current_not_exception`). 188 adds `server_version`; the user's mark is 272's open Version Span. Event Versions and, while it stays, `unsent_change` refer to it instead of carrying the three columns; the CalDAV tables' joins go through it.
- **An Exception whose recurrence ID changes form** (its Recurring Event's start changed its zone or kind, ADR 0022), by an edit, an Undo, a redo, an import or an Incoming Sync, keeps its `event` row: the new recurrence ID (`Loaded::conform_exceptions`, `core/src/event/mod.rs`) is updated on it, and its versions and marks stay (decided 2026-12-13). Nothing makes a new Event for a changed form. A test (from the review of the design, 2026-12-13): change the Recurring Event's zone without sending it, then an Incoming Sync brings a change to the Exception under the server's old form of its recurrence ID; it is matched to the Exception's `event` row and compared as a change, not taken as a delete and a create.
- **The view `event` becomes `event_row`,** as the table takes the name; it still shows the versions whose `end` is empty until 272.
- **The IDs inside the core:** today's `EventId` (`store/mod.rs:52`), an Event Version's row ID, becomes `EventVersionId`; `EventId` is the ID of the Event's row, used inside the core only until 271.
- **The Store Check:** 179's rules naming the three columns read them through `event`.

Spec: "Calendar History"; "Local Store". ADRs 0023 ("Events, Event Versions and Version Spans", Consequences), 0022. Layout: "Tables (end state)"; "By phase", P2, 270.

**Blocked by:** 182, 274

**Status:** done

**Effort:** M

- [x] The table `event`, with its unique indexes and `AUTOINCREMENT`; `event_version` and `unsent_change` refer to it and no longer carry Calendar, UID and recurrence ID; the view is `event_row`
- [x] An Exception keeps its `event` row when its Recurring Event's start changes zone, and when that change is undone
- [x] With that change unsent, an Incoming Sync's change to the Exception in the server's old form is matched to the same `event` row
- [x] `EventVersionId` for an Event Version's row ID, `EventId` for the Event's
- [x] The existing tests pass, rewritten only where they name the old columns

## Comments

- 2026-12-13 (with the user): code-only names approved: `EventId`, the ID of the Event's row in `event`, and `EventVersionId`, an Event Version's row ID (today's `EventId`). `incoming_version` renamed `incoming_event_version`.
- 2026-12-13 (implementation): Started from commit 2413da936bb1e7b84f59818ec7cb66ad8ff65e5f.
  - Decision, for review: a replace in one Calendar keeps the Event's row and updates its recurrence ID; a move to another Calendar makes a new row; a create or replace whose key names a row already (a deleted Event's) joins that row (`SnapshotWriter::replace`, `history/mod.rs`). Strongest con: a re-form whose new key meets a deleted Event's row joins that row, so the Event's ID changes in that rare case, which the window will see from 271.
  - Decision, for review: an Undo writes each restored Exception in the form the Recurring Event it leaves gives it (`Loaded::in_form`, `event/mod.rs`), the Events that aren't Exceptions first (`Write::order`, `history/undo.rs`). Older versions read the recurrence ID in today's form (ADR 0023), so written as read, the Exception was re-formed again in the same Snapshot, a zero-length Event Version. Strongest con: the Undo's writes now depend on their order; 273's Version Spans may make this simpler.
  - Decision, for review: `event_version_current_start` lost the Calendar (`start_utc` where `end IS NULL`), as the Calendar is on `event`; the grid filters it after the join. Strongest con: a window over few Calendars of many reads every Calendar's Event Versions in the range (223's benchmark has one Calendar).
  - Decision, for review: readers of past versions read `event_version` joined to `event` through one subquery, `EVENT_VERSIONS` (code only, new term; `store/sql/mod.rs`). Strongest con: a subquery in a `format!`, not a view; a view `event_version_with_key` would be a schema name to agree.
  - Decision, for review: a calendar, UID or recurrence ID that doesn't read is named at its Event Version's row (`StoredRow::event_version`), not at the `event` row. Strongest con: the message names the version, though the value lives on the Event.
  - Removed the test `an_unsent_change_with_an_unreadable_recurrence_id_stops_freecal_but_sends` (`caldav_send.rs`): an Unsent Change holds no recurrence ID any more; the unreadable one on `event` is the case of `an_exception_with_an_unreadable_recurrence_id_stops_freecal_on_sending`.
  - `Harness::arrange_local_store` runs past the trigger on `event` too.
  - Conformance Breaches: none.
- 2026-12-13 (with the user, after the implementation), for the review:
  - Decided: the view `event_row` is renamed `current_event_version`: each row is the user's current Event Version, with its Event's ID, Calendar, UID and recurrence ID. The glossary term Event Row retires; its entries say "current Event Version", or "Event" where they mean the Event (Sent Event Rows: "the current Event Versions of one Calendar and UID as the Sender read them", until 192 removes the term). Done as the first fix of the review (`Ticket 270 review: …`): the schema, the readers, `Harness::event_row`, the tests' SQL, `GLOSSARY.md`, ADR 0023 (line 76), the layout plan's row for the view and this ticket's first box.
  - Open: a re-form goes through `SnapshotWriter::replace`, so it also writes a new Event Version with the same content, though the recurrence ID is no longer in the version; the layout plan meant an update of the Event's row alone. A re-form must still count as a change to send, which today the Unsent Change carries; from 192 what to send is the difference between the marks, which a change only on the row doesn't show (ADR 0023: the server's version reads under today's form too). For the review or 192.
  - Decided: a re-form updates the Events' rows only, every row of the UID; ticket 277, before 272. It supersedes the open point above on the version a re-form writes.
  - Decided: decision 2 (an Undo writes restored Exceptions in the restored form, the Events that aren't Exceptions first) is accepted with no fix in the review; ticket 277 removes `Loaded::in_form` and the Exceptions-last part of `Write::order`.
  - Decided: decision 3 (`event_version_current_start` without the Calendar) is accepted; ticket 223 measures it with several Calendars, few of them shown.
  - Decided: decision 4 (`EVENT_VERSIONS`, a subquery in a constant) is accepted, and the term `EVENT_VERSIONS` approved (code only); 275 chooses the shape the readers of the past read Version Spans through.
  - Decided: decision 5 is changed in the review: a calendar, UID or recurrence ID that doesn't read is named at its `event` row, the row it is stored in (`StoredRow`, `store/sql/mod.rs`); the readers select the Event's ID with it.
