# 263: Exceptions beside an Event that doesn't repeat are stored as the server has them

**What to build:** decided with the user on 2026-12-08 (grilling on broken server shapes; ADR 0022). Some servers hold a resource whose Event doesn't repeat, with Exceptions of the same UID beside it, which RFC 5545 doesn't allow. Today the CalDAV reader makes it an Ignored Resource (`Holds::ExceptionsOfASingleEvent`, `core/src/sync/caldav/mod.rs:101`; `Ignored::ExceptionsOfASingleEvent`, `incoming.rs:194`), so the user doesn't see Events every other client shows in some form.

- An Incoming Sync stores such a resource as the server has it: its Event that doesn't repeat, and each Exception, which has no Recurring Event and so is an Event of its own (GLOSSARY.md, "Recurring Event"), as an Exception whose Recurring Event is absent already is (`Loaded::recurring`, `core/src/event/mod.rs`). Its recurrence ID takes the form for an Exception without its Recurring Event (ADR 0022).
- `Holds::ExceptionsOfASingleEvent` and `Ignored::ExceptionsOfASingleEvent` go, with their Log text and tests.
- FreeCal never writes to the server only to repair it. Before any change by the user to an Event of that UID (an edit, a deletion, making it repeat, a change of one Exception), in the change's Snapshot, each Exception becomes a single Event with a new UID and no recurrence ID, in the same Calendar, with its fields as they are; then the change applies. No dialog asks: the window shows the same Events before and after. The Outgoing Sync then rewrites the original resource with the Event alone and creates one resource per split-off Event.
- The sender refuses to build a resource with Exceptions beside an Event that doesn't repeat, so FreeCal never sends this form (ADR 0021: a failure, not a Log line).
- The Store Check's rule `EXCEPTIONS_ONLY_OF_A_RECURRING_EVENT` (`core/src/store/check.rs`) holds for Local Calendars only: there, a UID whose Event that isn't an Exception doesn't repeat has no current Exceptions, as FreeCal never makes the shape (the import splits it, a change by the user splits it first, a move into a Local Calendar is a change by the user). In a server Calendar the shape is allowed, as only an Incoming Sync brings it. Its text says so. Added 2026-12-09 from the discussion of the third P2 `/simplify`.
- Every path that loads the UID's Events works with this shape: `Loaded::recurring_event` (`core/src/event/mod.rs:329`) panics where the Event isn't there and must not be reached for an Exception of this shape; edits, deletion, Undo, the Server Event Merge and the Store Check are checked for it.
- An import keeps splitting such a file into single Events with derived UIDs (`ImportedEvent::single_beside`, `core/src/import/mod.rs`), as decided before: a file is FreeCal's to store, a server's resource isn't.
- No text in the details dialog says what these Events are (decided 2026-12-08).

Spec: "Recurrence"; "Untrusted content". ADR 0019, ADR 0021, ADR 0022. Layout: "By phase", P2, 263.

**Blocked by:** 258, 187

**Status:** ready-for-agent

**Effort:** M

**Version:** 0.2

- [ ] An Incoming Sync of a resource with an Event that doesn't repeat and two Exceptions shows three Events, at their own times, and records no Ignored Resource (test through the core interface, written first and failing)
- [ ] Renaming the Event that doesn't repeat makes both Exceptions single Events with new UIDs and their fields as they were, in the same Snapshot; the Outgoing Sync updates the original resource with the Event alone and creates two resources
- [ ] The same for a change of one Exception, a deletion of the Event, and making the Event repeat, with no dialog
- [ ] An Undo of that Snapshot brings back the three Events as they were, with the original UIDs
- [ ] The sender refuses a resource with Exceptions beside an Event that doesn't repeat
- [ ] The Store Check reports Exceptions beside an Event that doesn't repeat in a Local Calendar, and passes them in a server Calendar
- [ ] Opening, editing, deleting and undoing each of the three never panics, and the Store Check passes after each
- [ ] A fetch of the same resource again with the same content is no change
- [ ] `recurring_schedule` (361) says everywhere which Event gives a UID's recurrence IDs their form: the writer (`schedule_of`), the Undo (`in_one_form`), `Loaded::schedule`, the matching (`sync/matching.rs`), the plan (`sync/plan.rs`) and the Store Check; a test for each whose result an Exception beside an Event that doesn't repeat would change

## Comments

- 2026-12-08 (with the user): replaces the repair at read with a Pending Repair (Q33 of the grilling); the import keeps splitting (Q34). Strongest con, accepted: other clients may keep showing the resource otherwise, as FreeCal never repairs it.
- 2026-12-08 (with the user, Q41): any change to an Event of the UID splits the Exceptions off first, with no dialog, so FreeCal never sends this form; replaces the rules for deleting the Event and making it repeat. Strongest con, accepted: a rename in FreeCal visibly restructures the Event in other clients, and the split-off Events' history begins there. Events with other attendees can't be changed (US-46), so no new invitations follow.
- 2026-12-09 (with the user, from the third P2 `/simplify`): the Store Check's rule narrowed to Local Calendars rather than deleted, so Local Calendars stay checked. Strongest con, accepted: in a server Calendar the Store Check doesn't catch FreeCal making the shape itself (a bug in the split before a change); only the sender's refusal does, at send time. Once 188 gives each Event Version the server's Current-Version Mark, the rule can tighten to: allowed only where every current Event Version of the UID is one the server holds.
- 2026-12-17: From the review of 284: the reader (`recurring_start`, `ical/read/mod.rs`) gives an Exception beside an Event that doesn't repeat its recurrence ID in the form for one without a Recurring Event (ADR 0022, amended in 284), but the writer (`schedule_of`, `ical/write/mod.rs`), the Undo (`in_one_form`, `history/undo.rs`) and `Loaded::schedule` (`event/mod.rs`) still take the form beside that Event's start. Unreachable while the Store Check refuses such Exceptions; this ticket makes them reachable, so it gives those three the reader's rule.
- 2027-01-01: From the review of 187, whose Sender now builds such a resource through the writer. Until this ticket no such resource is stored, as the sync ignores it and an import splits it. Two things to settle here. (1) The writer takes the start of an Event that doesn't repeat for the form of a recurrence ID (`schedule_of`, `Floating::recurring`), so a floating one beside a start with a zone, or one with a zone beside a pinned start, comes back as another (tried in the review: the read-back stops a debug build, the Store Check would report it, a release build would send it); the refusal in the sender, and the split before a change, end this. (2) An Event with only `RDATE`s counts here as one that doesn't repeat (`recurring_start`, `ical/read/mod.rs`), though RFC 5545 makes it a Recurring Event whose Exceptions are valid: today its resource is an Ignored Resource, and the split would turn valid Exceptions into single Events on the server. Ticket 73 reads `RDATE`; decide whether the split waits for it.
- 2027-01-02, with the user (architecture review before part C): into 0.2, before 210. The comment of 2026-12-17 names three places that take the form from an Event that doesn't repeat; the matching, the plan and the Store Check do too. All use 361's `recurring_schedule`, a box of its own. The import's split is in `SettledUid` since 361. If this turns out too large, that box is the part to split off.
