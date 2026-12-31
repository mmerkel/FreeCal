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

**Status:** done

**Effort:** M

- [x] `recurrence_id` is on `entry_version`; an update of an `event_entry` row is refused
- [x] The trigger refuses a second current Exception on one Occurrence, and a recurrence ID that doesn't agree with `is_exception`; a deleted Exception on the Occurrence is no obstacle
- [x] An Exception deleted and made again on its Occurrence is another Event Entry, with a History of its own
- [x] A re-form keeps the Event Entry, writes an Entry Version and shows no line in An Event's History
- [x] The Undo bug is gone: an import makes a weekly series at 18:00 all-day, whose Exception has the recurrence ID 12 October 08:00; Ctrl+Z gives it back exactly that
- [x] The same with a second Exception at 12 October 18:00: Ctrl+Z restores both
- [x] Both cases through an Incoming Sync
- [x] An Undo of a deletion whose Occurrence has another Exception by now asks, and either answer works
- [x] `Loaded::in_form`, `versions::conform_event_entry` and the Exceptions-last part of `Write::order` are gone
- [x] The Store Check asks the trigger's rules and the form of the current Exceptions

## Comments

- 2026-12-13 (with the user): 278 ends every Exception's Occurrence on a change to or from all-day, so the user's changes re-form only on a change of time zone, and the collision comes only from incoming Exceptions. Built after 278 so it covers what remains; open questions 1 and 2 shrink with it.
- 2026-12-13 (with the user, for this ticket's grilling): with 278 and the direction in 247's comment (an Event's zone is set once, when it is created, and never changed by the user), none of the user's changes re-forms a recurrence ID: a change of time, day or all-day ends the Exceptions' Occurrences (258, 278), a rule change and "this and following events" keep or make new rows. What still re-forms: an Incoming Sync whose series changed zone or kind (264), an import that replaces such a UID, the Undo of that import, the server's side of a Conflict over the series' zone (190), and 251's setting or removing "No time zone" if 247 keeps it. So a collision with a deleted Event's row (open question 1) comes only from incoming data. Re-scope this ticket to those paths after 247's grilling; ask whether the re-form must then be a row update at all, or whether an incoming re-form can be a delete and create of the Exceptions, as the incoming Server Object replaces its UID anyway.
- 2026-12-13 (with the user): blocked by 247, whose grilling is held first; 272 stays behind this ticket.
- 2026-12-15 (from the review of 270), for the grilling: from a time to a date the form loses the time of day, so an Undo can't give the Exception its recurrence ID back. Steps: a weekly series at 18:00 with an Exception whose recurrence ID is 12 October 08:00 (it names no Occurrence); the series becomes all-day, which makes the recurrence ID the date 12 October; Ctrl+Z brings the Exception back at 12 October 18:00, where it takes the place of the series' own Occurrence. With a second Exception at 12 October 18:00, Ctrl+Z stops FreeCal as a Local Store Malfunction. An import that makes the UID all-day does it, so 278 doesn't end it; an Incoming Sync probably does too (not tried). ADR 0023's "today's form, which names the same Occurrence" needs an answer for it: a delete and create of the Exceptions for an incoming change of kind (the question above) would keep each old recurrence ID on its own row. Strongest con: the Exception is then another Event, with a History of its own. Whatever is decided needs a test of both cases: the recurrence ID after the Undo, and the two Exceptions on one day.
- 2026-12-15 (with the user): rewritten; the comments above are about the ticket as it was. The open questions are gone: a deleted Exception keeps its versions as they are, can't collide and needs no form; a change of form always comes with a version of the Recurring Event, so no Snapshot changes rows only. Decided: (1) the recurrence ID on the Entry Version, the Event Entry's ID as the Exception's identity; strongest con: a trigger in place of a unique index. (2) The trigger; strongest con: logic written by hand, which must cover every way a version becomes current. (3) The user's creation never looks back, only an Incoming Sync does (282); strongest con: where the user deleted and made an Exception again, changes to different fields on both sides are a Conflict instead of combined. Not blocked by 247 and 278 any more.
- 2026-12-15 (with the user): approved, code only: `is_exception`.
- 2026-12-16 (from 281, with the user): the comparison pairs by recurrence ID, so it can combine versions of two Event Entries (`OccurrenceOutcome::Combined` in `compared`, `history/undo.rs`): an Exception edited, deleted and made again, then an Undo of the edit. "The Undo asks" covers this case too, not only an Undo of the deletion; it needs a test. The content of another Event Entry in `SnapshotWriter::make_current` and its unit test go with this ticket.
- 2026-12-16 (from the review of 281): `SnapshotWriter::make_current` asserts in every build that the Event Entry and its content are both an Exception's or neither. This ticket's trigger holds that, so the assertion goes, and its test asks for the trigger's refusal instead.
- 2026-12-16 (implementation): Started from commit 453c8920279f6be456e6421ac2204263eb7f13e1.
- 2026-12-16 (implementation): built whole; the Undo's part was not split off.
  - **Decisions, for review:**
    1. An Undo counts the Event Entry as part of a version: it also asks where the other Exception on the Occurrence has the same content. Strongest con: a question where the user sees no difference.
    2. The key of a deleted Exception names the Occurrence's current Event Entry, else the one written last (`Store::event_entry_of`). Strongest con: the History of an older deleted one can't be reached until 271 names Event Entries by ID.
    3. The Unsent Changes shown on an Event are those of current Event Entries only, so an Exception made again waits since it was made again (`Store::unsent_changes_of`). Strongest con: that the deletion before it has waited longer isn't shown.
    4. `is_exception` has the default 0. Strongest con: a forgotten value is refused only when the first Entry Version is written, by the trigger, not on the Event Entry's row.
    5. "All over the later changes" where the versions left would not fit together (two Exceptions of one recurrence ID) leaves the whole Event as it was before the Snapshot. Strongest con: a later Exception that has nothing to do with the collision goes too; the question names it among the later changes.
  - **New terms** (new term, all code only): `SnapshotWriter::write_contents`, writes the content each of some Event Entries has afterwards, none for one deleted; `VersionsByOccurrence`, the Entry Versions of one side of an Undo's comparison by Occurrence; `of_one_event_entry`, the step of the Undo that makes versions of two Event Entries a Conflict instead of combining them; `in_one_form`, the step that gives the Exceptions an Undo leaves their final recurrence IDs and finds two of one; `event_entry_to_add_to`, the Event Entry a created Event's version goes to; `EntryVersion` (was `KeyVersion`), an Entry Version with the Snapshots it began and ended with; the Store Check's invariants `recurrence_id_of_an_exception` and `one_current_exception`.
  - **Departures:** in the layout plan, 277 and the tables `entry_version` and `event_entry`. `SnapshotWriter::make_current` is gone, not only its other Event Entry's content.
  - **Found on the way:** the Store Check panicked in the iCalendar writer on two current Exceptions of one Occurrence instead of reporting them; it now reports them and doesn't write that Event.
  - Switched-off tests: none turned off or on.
  - Conformance Breaches: none
- 2026-12-16 (with the user): the five decisions above.
  1. Approved: the Event Entry counts as part of a version, so "the Undo asks" has no exception for equal content.
  2. Approved, until 271.
  3. Approved. A Calendar's count of Unsent Changes is then 2 for an Exception deleted and made again before a sync, one per Event Entry; that is fine and gets no rule of its own. The query goes with 192, whose "since when" gives the same time.
  4. Changed: `is_exception` has no default, so the Local Store refuses an Event Entry's row without it.
  5. Approved as a safety net: no test reaches it and no case is known that would. That a later Exception goes when the whole Event goes back is the Event Comparison's rule already (`compare_event`: one side changed the Recurring Event, the other an Exception), not this decision's.
  - Conformance Breaches: none
- 2026-12-16: Review of 453c892..63ea5bd.
  - Fixed: an Undo brought an Exception back with another recurrence ID where its content had not changed and the old form can't be computed (ADR 0022): one in the hour a clock change repeats, and one stored alone with a date or a floating time, after an import that changed or added the series. `compared` (`history/undo.rs`) now takes the recurrence ID from the version the Snapshot ended, unless something since put it into another form. Older than this ticket.
  - Fixed: an Undo stopped FreeCal as a Local Store Malfunction where two valid Exceptions have one form in the comparison: two in the hour a clock change repeats, and, when the question looks up the later changes, two on one day in a state between all-day ones. `side` keeps them apart: the first by recurrence ID takes the form, as in an import, the others stay as stored. Two stored with one recurrence ID still stop FreeCal. Strongest con: such a second Exception pairs with nothing in the other form, so a later change to it can be a Conflict instead of being combined. Older than this ticket.
  - Fixed: `Store::event_entry_of` read the foreign key `event_entry` through `row_id` instead of `stored`.
  - Fixed: comments: the Store Check test's said a recurrence ID that doesn't read is reported at its Event Entry's row; `only_re_formed`'s said every version of one Event Entry is of one Occurrence and named nothing that holds it (the callers of the Snapshot Writer and review do, and the comment says why no type or trigger can); the module comment of `event_history.rs` left out that a version only re-formed has no line; over-long lines wrapped.
  - Fixed: the skill `run-freecal` inserted an Event Entry without `is_exception`, which the Local Store refuses since decision 4.
  - Fixed (judgement calls): the struct `EntryVersion` is `EntryVersionWithSnapshots`, as Entry Version is the glossary's word for the content alone (strongest con: long); the map of contents is the type `ContentsAfterwards` (strongest con: an alias, so the compiler doesn't tell it from another such map); `compared` gives its last step to `as_before` and `contents_afterwards` (strongest con: two functions with one caller each).
  - Declined, for review, follow-up: none.
  - **New terms** (new term, all code only), besides those of the implementation: `ContentsAfterwards`, the content each of some Event Entries has after a write, none for one deleted; `as_before`, the whole Event as the Snapshot found it; `contents_afterwards`, what is written so that only the versions an Undo leaves are current; `EntryVersionWithSnapshots`, in place of `EntryVersion`. Not listed by the implementation: `only_re_formed`, whether two versions differ in the recurrence ID alone; `content_in_form_of`, a version's content with another's recurrence ID; `Compared::Decided` (was `Writes`), what an Undo of one Event writes; `Store::entry_versions_of`, `Store::calendar_and_uid_of`, `Store::current_version_of`, `Store::event_entry_not_exception`, reads by or of an Event Entry; the index `event_entry_uid`; the triggers `event_entry_never_changes`, `entry_version_one_current_exception` and `entry_version_recurrence_id_of_an_exception`.
  - Conformance Breaches: none
