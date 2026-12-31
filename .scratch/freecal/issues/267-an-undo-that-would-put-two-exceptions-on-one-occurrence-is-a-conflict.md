# 267: An Undo that would put two Exceptions on one Occurrence is a Conflict

**What to build:** decided with the user on 2026-12-10, from decision 3 of 259's part 2. An Undo can bring back an Exception in the form of an earlier start while a later change of the Recurring Event's timing stays. Example: the user deletes the Exception at 20:00 of a series with another at 18:00 that day, then makes the series all-day, then takes back the deletion alone. The Exception at 20:00 would come back onto the date the one at 18:00 holds. Since 259, the step that puts a UID's Exceptions into their start's form after Undo's writes (`Loaded::conform_exceptions`, `core/src/event/mod.rs`) keeps such an Exception as a single Event with a new UID. The user rejects that: the Event would not be as it was before the Undo, and nobody chose it.

The two changes can't be combined, so the Event is a Conflict (ADR 0020, "Where both changed"), and the Undo asks first as for any Conflict:

- Where Undo plans its writes (`compared`, `core/src/history/undo.rs`), after combining, it checks whether the Exceptions the writes leave would put two on one Occurrence in the form of the start the Undo leaves (the deciding step, `Loaded::conformed_exceptions`, or its rule). If they would, the Event is a Conflict. Its later changes name the Snapshot that changed the series' timing.
- "The others" (`UndoAnswer::TheOthers`) leaves the Recurring Event as it is now and takes back the rest.
- "All over the later changes" (`UndoAnswer::AllOverTheLaterChanges`) takes the Recurring Event back as it was, the Event that isn't an Exception (its start) included, not only the colliding Exceptions, so that the Exceptions fit again.
- Narrow: only where the Exceptions would collide. A later change of timing that leaves every Exception its own Occurrence still combines as today.
- `Loaded::conform_exceptions` no longer keeps an Exception as a single Event: a collision there is a Local Store Malfunction, as nothing that plans its writes leaves one.

Considered (with the user, 2026-12-10): keeping it as a single Event (259 as built), which changes the Event into something it never was without asking; refusing the whole Undo, which blocks every other Event in it; leaving the Event out with a new reason, as a Read-only Calendar is, which needs a new line in the question and gives the user no way to win. Strongest con, accepted: winning takes back whatever else the later change did to the Event that isn't an Exception, e.g. a title changed while making the series all-day, though the Undo itself never touched it.

Spec: "Undo". ADR 0020, ADR 0021, ADR 0022. Layout: "By phase", P2, 267.

**Blocked by:** none

**Status:** done

**Effort:** M

- [x] An Undo of the deletion of an Exception, after a change made its series all-day and left another Exception on that day, is reported as a Conflict, its later changes naming the Snapshot that made it all-day (test through the core interface where a sequence reaches it, else of `compared` with the Calendar History set up directly; written first and failing)
- [x] Answered "the others", the Recurring Event stays as it is now; answered "all over the later changes", it is as it was before the deletion, its timed start and both Exceptions included, and the Store Check passes
- [x] An Undo after a later change of timing that leaves every Exception its own Occurrence combines as before, without a Conflict
- [x] `Loaded::conform_exceptions` stops FreeCal as a Local Store Malfunction where two Exceptions take one form, and keeps none as a single Event

## Comments

- 2026-12-10 (/implement-redesign): Started from commit 3beb931.
- 2026-12-10 (/implement-redesign), decision, for review: **no check of its own in `compared`.** The Event Comparison already makes every such Undo a Conflict of the whole UID, by two rules of ADR 0020's "Where both changed" (`compare_event`, `core/src/comparison/mod.rs`): an Exception the Undo takes back beside a later change of the Recurring Event is a Conflict of the UID; and a change of the Recurring Event's times against another group of it can't be combined. So no Undo's writes leave two Exceptions on one Occurrence where each side was stored in its own form: the start the writes leave is ours' or theirs' (or theirs' times combined with ours' other groups), and the Exceptions beside it are that side's. "All over the later changes" takes the whole UID back to how it was, every Exception included, more than the ticket's "the Event that isn't an Exception included", which no rule needs. A check in `compared` would be code no state reaches, so neither it nor a win that takes back only the colliding Exceptions was built. Strongest con: the guarantee rests on those two rules; a later ticket that loosens either (combining times with title, or a Recurring Event with an Exception) lets an Undo reach `conform_exceptions`'s Local Store Malfunction, stopping FreeCal instead of asking. The comment where Undo conforms its Exceptions (`write`, `history/undo.rs`) names the rule it relies on.
- 2026-12-10 (/implement-redesign), decision, for review: **box 3 has no test.** No Undo of a change to a Recurring Event or its Exceptions combines with a later change of its timing: tried with a location changed for the series (the Exception with a location of its own) and then all-day, the Recurring Event's times against its location are a Conflict. As nothing new reports a Conflict, every Undo combines or conflicts exactly as before; the box is ticked on that. Strongest con: "narrow" is held by having no check, not by a test.
- Box 1's test (`an_undo_that_would_put_two_exceptions_on_one_day_is_a_conflict`, `core/tests/recurrence_scopes.rs`) passed when first written, for the reason above; it covers boxes 1 and 2 through the core interface ("the others" changes nothing, so it fails with `UndoChangesNothing` and the Event stays all-day; "all over the later changes" brings back the timed series with both Exceptions, and the Store Check passes as the harness drops). Box 4's test is a unit test (`conforming_two_exceptions_into_one_form_stops_freecal`, `core/src/event/mod.rs`) with the Local Store set up directly, as no sequence reaches it.
- Built: the step that conforms a UID's Exceptions after Undo's writes (`Loaded::conform_exceptions`, `core/src/event/mod.rs`) stops FreeCal as a Local Store Malfunction at the recurrence ID of an Exception whose form an earlier one took, through `SnapshotWriter::second_version_of_an_occurrence` (`core/src/history/mod.rs`), which finds the Event Version's row by the Exception's Combined Event Key (an `EventId` stays inside the Local Store and the Calendar History). It keeps none as a single Event.
- Switched-off tests: none turned off or on. New terms: none. Departures: in the layout plan's 267 line.
- Conformance Breaches: none.
- 2026-12-10 (with the user): both decisions approved: no check of its own in `compared`, and box 3 without a test.
- 2026-12-10 (/code-review-redesign): Review of 3beb931..b8b5eb3.
  - Fixed: the new step that stops FreeCal at an Exception's row (`SnapshotWriter::second_version_of_an_occurrence`, `core/src/history/mod.rs`) had been put between the doc comment of the read of a current Event Version (`SnapshotWriter::current`) and that function, so it took that doc's first lines and `current` had none. The doc is back on `current`.
  - Fixed: the doc of `Loaded::conform_exceptions` (`core/src/event/mod.rs`) and of its unit test said "nothing that plans its writes leaves that (ticket 267)"; they now name what holds it, the Event Comparison's Conflict of the UID for an Exception taken back beside a later change of the Recurring Event (`compare_event`), as the comment in Undo's `write` does.
  - Declined: the Event Version ID and Calendar now travel as a pair into `second_version_of_an_occurrence` (`store/sql/mod.rs`) instead of a `UidEvent`. The Snapshot Writer's caller has no `UidEvent`, and the pair names exactly the row. Strongest con: two callers build the same pair.
  - Declined: `SnapshotWriter::second_version_of_an_occurrence` only finds the row and stops FreeCal, so it adds little. It is kept because an `EventId` stays inside the Local Store and the Calendar History. Strongest con: an extra method on the Snapshot Writer for a single caller.
  - Declined: the unit test builds its `EventFields` by hand. The similar helpers (`comparison/tests.rs`, `ical/write/tests.rs`) are private to their modules. Strongest con: a third copy of a field list that grows with `EventFields`.
  - Declined: the unit test checks "keeps none as a single Event" only through the panic rolling the Snapshot back. With the panic, no write can stay. Strongest con: a later change that commits before conforming wouldn't be caught by this test.
  - Checked: the Event Comparison makes every Undo that could leave two Exceptions in one form a Conflict of the whole UID, and Undo's `write` (Redo included) is the only caller of `conform_exceptions`. Import and the pairing of a split use only `conformed_exceptions`. This agrees with the approved decision "no check of its own in `compared`".
  - Decisions for review: none new. Follow-ups: none. New terms: none.
  - Conformance Breaches: none.
- 2026-12-15 (from the review of 278): since 278 the user's own change to all-day ends both Exceptions, so the example's series is made all-day by an import or a server. After the user's change the Undo is a Conflict too.
