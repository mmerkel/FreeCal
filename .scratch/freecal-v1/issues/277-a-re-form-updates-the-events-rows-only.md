# 277: A re-form updates the Events' rows only

**What to build:** An Exception's recurrence ID says which Occurrence of its Recurring Event it replaces; it changes only when the Recurring Event's start changes zone or kind (ADR 0022), never on its own. So a re-form is not content: it updates the recurrence ID on the Event's row and writes no Event Version. It updates every `event` row of the Calendar and UID, those of deleted Events too, so that every row of a UID is in today's form and one Occurrence never has two rows. Decided with the user on 2026-12-13, after 270 (see 270's comments).

- **The re-form** (`Loaded::conform_exceptions`, `event/mod.rs`): calls a new Snapshot Writer operation in place of `SnapshotWriter::replace`, which updates the recurrence ID of each `event` row of the UID, deleted Events' rows included. No Event Version is written for it, and no Unsent Change: the Recurring Event's change sends the whole UID (one resource per UID on CalDAV; from 192, the difference between the marks).
- **The collision:** a change to all-day can give two rows one day (ADR 0022 leaves the day to the first live Exception). A live Exception wins over a deleted Event's row; what happens to the losing row is open (below).
- **The Undo** (`history/undo.rs`): a recurrence ID that differs only in form is no change; 270's `Loaded::in_form` and `Write::order` by Exceptions go.
- **The Store Check** (`store/check.rs`): every `event` row of a UID, deleted Events' too, has its recurrence ID in the form its Recurring Event's start gives.
- **ADR 0023** amended: a re-form is an update of the Events' rows, recorded in no Snapshot.

**Open, to decide before building:**
1. The losing deleted row in a collision: removed with its Event Versions (then an Undo of that Event's deletion can't bring it back), or left in its old form (then the rare two-rows case stays for it).
2. A deleted Event whose Recurring Event is deleted too: which start gives its form, or does it keep its last form.
3. A Snapshot that changes only rows (a re-form with nothing else): can it happen (an Incoming Sync?), and is it then a Snapshot at all.

Spec: "Calendar History". ADRs 0022, 0023 ("Events, Event Versions and Version Spans"). Layout: "By phase", P2, 277.

**Blocked by:** 247, 270, 278

**Status:** needs-info

**Effort:** M

- [ ] A re-form writes no Event Version and no Unsent Change; it updates the recurrence ID on the `event` row of each Exception of the UID, deleted Events' included
- [ ] An Exception made on an Occurrence whose deleted Exception's row was re-formed joins that row
- [ ] The collision rule as decided, with a test
- [ ] An Undo of a zone or kind change writes no Event Version for the Exceptions; `Loaded::in_form` and `Write::order` by Exceptions are gone
- [ ] The Store Check checks the form of deleted Events' rows too
- [ ] ADR 0023 amended

## Comments
- 2026-12-13 (with the user): 278 ends every Exception's Occurrence on a change to or from all-day, so the user's changes re-form only on a change of time zone, and the collision comes only from incoming Exceptions. Built after 278 so it covers what remains; open questions 1 and 2 shrink with it.
- 2026-12-13 (with the user, for this ticket's grilling): with 278 and the direction in 247's comment (an Event's zone is set once, when it is created, and never changed by the user), none of the user's changes re-forms a recurrence ID: a change of time, day or all-day ends the Exceptions' Occurrences (258, 278), a rule change and "this and following events" keep or make new rows. What still re-forms: an Incoming Sync whose series changed zone or kind (264), an import that replaces such a UID, the Undo of that import, the server's side of a Conflict over the series' zone (190), and 251's setting or removing "No time zone" if 247 keeps it. So a collision with a deleted Event's row (open question 1) comes only from incoming data. Re-scope this ticket to those paths after 247's grilling; ask whether the re-form must then be a row update at all, or whether an incoming re-form can be a delete and create of the Exceptions, as the incoming Server Object replaces its UID anyway.
- 2026-12-13 (with the user): blocked by 247, whose grilling is held first; 272 stays behind this ticket.
- 2026-12-15 (from the review of 270), for the grilling: from a time to a date the form loses the time of day, so an Undo can't give the Exception its recurrence ID back. Steps: a weekly series at 18:00 with an Exception whose recurrence ID is 12 October 08:00 (it names no Occurrence); the series becomes all-day, which makes the recurrence ID the date 12 October; Ctrl+Z brings the Exception back at 12 October 18:00, where it takes the place of the series' own Occurrence. With a second Exception at 12 October 18:00, Ctrl+Z stops FreeCal as a Local Store Malfunction. An import that makes the UID all-day does it, so 278 doesn't end it; an Incoming Sync probably does too (not tried). ADR 0023's "today's form, which names the same Occurrence" needs an answer for it: a delete and create of the Exceptions for an incoming change of kind (the question above) would keep each old recurrence ID on its own row. Strongest con: the Exception is then another Event, with a History of its own. Whatever is decided needs a test of both cases: the recurrence ID after the Undo, and the two Exceptions on one day.
