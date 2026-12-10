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

**Status:** ready-for-agent

**Effort:** M

- [ ] An Undo of the deletion of an Exception, after a change made its series all-day and left another Exception on that day, is reported as a Conflict, its later changes naming the Snapshot that made it all-day (test through the core interface where a sequence reaches it, else of `compared` with the Calendar History set up directly; written first and failing)
- [ ] Answered "the others", the Recurring Event stays as it is now; answered "all over the later changes", it is as it was before the deletion, its timed start and both Exceptions included, and the Store Check passes
- [ ] An Undo after a later change of timing that leaves every Exception its own Occurrence combines as before, without a Conflict
- [ ] `Loaded::conform_exceptions` stops FreeCal as a Local Store Malfunction where two Exceptions take one form, and keeps none as a single Event

## Comments
