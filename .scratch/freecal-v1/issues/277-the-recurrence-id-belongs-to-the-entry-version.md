# 277: The recurrence ID belongs to the Entry Version

**What to build:** An Exception is identified by its Event Entry's ID; its recurrence ID only maps it to an Occurrence. So the recurrence ID is content and goes back from the Event Entry's row to the Entry Version, and a re-form is an ordinary new Entry Version (ADRs 0022, 0023). Decided with the user on 2026-12-15, in place of "a re-form updates the Events' rows only".

- **Schema** (`store/schema.rs`): `entry_version.recurrence_id`; `event_entry` loses it and gets `is_exception`, which never changes. A partial unique index on (`calendar_id`, `uid`) where not `is_exception`, deleted Event Entries included. A trigger refuses every update of `event_entry`. No migration for old data.
- **The trigger for one current Exception per Occurrence:** inserting a current Entry Version fails where another current one of the Calendar and UID has the same recurrence ID, and where having a recurrence ID doesn't agree with `is_exception`. It is checked at once, so writes end versions before they begin others. 272 moves it to the Version Span.
- **Creating** (`SnapshotWriter::create`): an Exception is always a new Event Entry, for the user's actions and an import; nothing looks among deleted ones. An Event Entry that isn't an Exception still joins the one of its Calendar and UID, as the index demands.
- **Changing** (`SnapshotWriter::replace`): keeps the Event Entry whatever happens to the recurrence ID; a move to another Calendar, or becoming or no longer being an Exception, makes a new one, as today. `versions::conform_event_entry` goes.
- **An Incoming Sync, until 282:** an incoming Exception is the user's current one of its Occurrence, else a new Event Entry.
- **The Undo** (`history/undo.rs`): writes each version's own recurrence ID; `Loaded::in_form` and the Exceptions-last part of `Write::order` go. Where another Exception took the Occurrence meanwhile, the Undo asks (267's rule), and never reaches the trigger.
- **An Event's History** (`history/event_history.rs`) leaves out a version that differs only in the form of its recurrence ID.
- **If it outgrows the session:** commit with `Loaded::in_form` and the order still there, and split their removal off.

Spec: "Calendar History". ADRs 0019, 0020, 0022, 0023. Layout: "By phase", P2, 277.

**Blocked by:** 279, 281

**Status:** ready-for-agent

**Effort:** M

- [ ] `recurrence_id` is on `entry_version`; an update of an `event_entry` row is refused
- [ ] The trigger refuses a second current Exception on one Occurrence, and a recurrence ID that doesn't agree with `is_exception`; a deleted Exception on the Occurrence is no obstacle
- [ ] An Exception deleted and made again on its Occurrence is another Event Entry, with a History of its own
- [ ] A re-form keeps the Event Entry, writes an Entry Version and shows no line in An Event's History
- [ ] The Undo bug is gone: an import makes a weekly series at 18:00 all-day, whose Exception has the recurrence ID 12 October 08:00; Ctrl+Z gives it back exactly that
- [ ] The same with a second Exception at 12 October 18:00: Ctrl+Z restores both
- [ ] Both cases through an Incoming Sync
- [ ] An Undo of a deletion whose Occurrence has another Exception by now asks, and either answer works
- [ ] `Loaded::in_form`, `versions::conform_event_entry` and the Exceptions-last part of `Write::order` are gone
- [ ] The Store Check asks the trigger's rules and the form of the current Exceptions

## Comments

- 2026-12-13 (with the user): 278 ends every Exception's Occurrence on a change to or from all-day, so the user's changes re-form only on a change of time zone, and the collision comes only from incoming Exceptions. Built after 278 so it covers what remains; open questions 1 and 2 shrink with it.
- 2026-12-13 (with the user, for this ticket's grilling): with 278 and the direction in 247's comment (an Event's zone is set once, when it is created, and never changed by the user), none of the user's changes re-forms a recurrence ID: a change of time, day or all-day ends the Exceptions' Occurrences (258, 278), a rule change and "this and following events" keep or make new rows. What still re-forms: an Incoming Sync whose series changed zone or kind (264), an import that replaces such a UID, the Undo of that import, the server's side of a Conflict over the series' zone (190), and 251's setting or removing "No time zone" if 247 keeps it. So a collision with a deleted Event's row (open question 1) comes only from incoming data. Re-scope this ticket to those paths after 247's grilling; ask whether the re-form must then be a row update at all, or whether an incoming re-form can be a delete and create of the Exceptions, as the incoming Server Object replaces its UID anyway.
- 2026-12-13 (with the user): blocked by 247, whose grilling is held first; 272 stays behind this ticket.
- 2026-12-15 (from the review of 270), for the grilling: from a time to a date the form loses the time of day, so an Undo can't give the Exception its recurrence ID back. Steps: a weekly series at 18:00 with an Exception whose recurrence ID is 12 October 08:00 (it names no Occurrence); the series becomes all-day, which makes the recurrence ID the date 12 October; Ctrl+Z brings the Exception back at 12 October 18:00, where it takes the place of the series' own Occurrence. With a second Exception at 12 October 18:00, Ctrl+Z stops FreeCal as a Local Store Malfunction. An import that makes the UID all-day does it, so 278 doesn't end it; an Incoming Sync probably does too (not tried). ADR 0023's "today's form, which names the same Occurrence" needs an answer for it: a delete and create of the Exceptions for an incoming change of kind (the question above) would keep each old recurrence ID on its own row. Strongest con: the Exception is then another Event, with a History of its own. Whatever is decided needs a test of both cases: the recurrence ID after the Undo, and the two Exceptions on one day.
- 2026-12-15 (with the user): rewritten; the comments above are about the ticket as it was. The open questions are gone: a deleted Exception keeps its versions as they are, can't collide and needs no form; a change of form always comes with a version of the Recurring Event, so no Snapshot changes rows only. Decided: (1) the recurrence ID on the Entry Version, the Event Entry's ID as the Exception's identity; strongest con: a trigger in place of a unique index. (2) The trigger; strongest con: logic written by hand, which must cover every way a version becomes current. (3) The user's creation never looks back, only an Incoming Sync does (282); strongest con: where the user deleted and made an Exception again, changes to different fields on both sides are a Conflict instead of combined. Not blocked by 247 and 278 any more.
- 2026-12-15 (with the user): approved, code only: `is_exception`.
- 2026-12-16 (from 281, with the user): the comparison pairs by recurrence ID, so it can combine versions of two Event Entries (`OccurrenceOutcome::Combined` in `compared`, `history/undo.rs`): an Exception edited, deleted and made again, then an Undo of the edit. "The Undo asks" covers this case too, not only an Undo of the deletion; it needs a test. The content of another Event Entry in `SnapshotWriter::make_current` and its unit test go with this ticket.
- 2026-12-16 (from the review of 281): `SnapshotWriter::make_current` asserts in every build that the Event Entry and its content are both an Exception's or neither. This ticket's trigger holds that, so the assertion goes, and its test asks for the trigger's refusal instead.
