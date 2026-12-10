# 259: A change of a Recurring Event's timing keeps Exceptions and Excluded Dates by their original start

**What to build:** decided with the user on 2026-12-05, replacing 253. A change of a Recurring Event's start, time zone or repeat rule ("all events", "this and following events") moves each Exception's recurrence ID and each Excluded Date by as many days and hours as its first Occurrence moved (`moved_start`, `core/src/event/rule.rs`, since 257; `all`, `following`, `carry_exceptions`, `core/src/event/scope.rs`). With a monthly or yearly rule the others move by another number of days, and a moved one names no Occurrence: a cancelled Occurrence comes back, an Exception is deleted without a word.

Nothing is moved by arithmetic any more, as with Google Calendar:

- Each Exception and Excluded Date keeps its original start, put into the changed Recurring Event's form as an incoming one is (ADR 0022: a new zone by its instant, a date beside an all-day start). It stays where the changed rule gives an Occurrence with that start, and its Occurrence is gone otherwise.
- So a move of the time, even by 15 minutes, leaves no Exception its Occurrence; a daily rule moved by a day keeps those on days the series still has; a new rule keeps those it still gives, as today.
- Exceptions with values of their own whose Occurrence goes are removed or kept as single Events, as the user chooses (258). Others go. An Excluded Date whose Occurrence goes is dropped, and the cancelled Occurrence comes back.
- The scope question says so, through `t`, in a line without a checkbox, e.g. "1 cancelled event comes back", counted by the core by the same step that drops them.
- An Exception that stays keeps its own start and end (see 260).
- An Exception whose recurrence ID named no Occurrence before the change follows the same rule: it stays where the changed rule gives its original start, and otherwise goes to 258's question. Only a change of timing does this; any other change keeps it (258, ADR 0022, decided 2026-12-08).
- The CalDAV sender pairs the Server Object's Exceptions with the changed ones by the same step (`moved_with`, `core/src/event/mod.rs`), if 187 and 189 have left it.
- A change of an Occurrence's date, by a drag or in the editor, is offered for "all events" only from the series' first Occurrence, for every rule, Exception or not; from any other only for "this event" and "this and following events", and the core refuses it too. A drag from 23:00 to 00:30 changes the date. A change of the time of day is offered for all events from any Occurrence. The question says why the choice is missing, through `t`, e.g. "Only the first event can move all events to another day" (a proposal).
- The Exception being changed for all events is removed when its Occurrence goes, whether or not 258's checkbox is ticked, and isn't counted; its values have become the series' (262). Where its Occurrence stays, as for a change of its title, it stays an Exception, as today.
- After an edit no details open (261), so no step needs to find where the changed Occurrence went.
- `moved_start` goes, and with it the block that moves the excluded dates, written out in both `all` and `following` (`event/scope.rs`) since 257.
- One step puts a UID's stored Exceptions into the form its new start gives them, after its Event that isn't an Exception is written (`Loaded::conform_exceptions`, `core/src/event/mod.rs`; ADR 0022). It rewrites each one whose stored form differs and decides once what happens when two take one form, as when a timed start becomes all-day. `carry_exceptions` is that step plus dropping the Exceptions whose Occurrence is gone. Undo (`left_start` and `conformed`, `core/src/history/undo.rs`) and the import (`Loaded::pair` and `write_paired`) call it in place of their own conforming. Added 2026-12-09 from the discussion of the third P2 `/simplify`.

Spec: US-42, US-43; "Recurrence". ADR 0022. ADR 0021. Layout: "By phase", P2, 259.

**Blocked by:** 258, 261

**Status:** ready-for-agent

**Effort:** M

- [ ] `FREQ=MONTHLY;COUNT=4` from 1 May 2026 with 1 June cancelled, "all events" moved to 30 April: the core counts one cancelled Occurrence that comes back, and no Occurrence on 31 May or 30 May is cancelled (test through the core interface, written first and failing)
- [ ] The same with an Exception on 1 June with its own title: it is counted for 258's question, and removed or kept as the user chose; it is never moved to another Occurrence
- [ ] A weekly Event moved by 15 minutes: every Exception with values of its own is counted, every Excluded Date comes back; for "this and following events" only those from the changed Occurrence on
- [ ] A daily Event whose first Occurrence moves by a day keeps the Exceptions and Excluded Dates on days it still has
- [ ] A change of the Recurring Event's time zone keeps those whose instant the series still has
- [ ] The question shows the line for cancelled Occurrences that come back, and none where none do
- [ ] The numbers counted equal what the change then drops
- [ ] The CalDAV sender pairs by the same step, if `moved_with` still exists
- [ ] A change of the date of an Occurrence other than the first, an Exception's too, isn't offered for "all events" and is refused by the core; a change of its time of day is offered and done; from the first Occurrence a change of date is offered
- [ ] An Exception whose time changes for all events is removed, with the box of 258 ticked or not; the other Exceptions whose Occurrence goes are counted and removed or kept as chosen
- [ ] An Undo brings back the Exceptions and Excluded Dates as they were
- [ ] A change for all events, an Undo and an import that change the start's zone, or make it all-day, all conform the Exceptions through `Loaded::conform_exceptions`; none conforms on its own
- [ ] Two Exceptions on one day at different times, when the start becomes all-day: the step's one rule applies, and the Store Check passes

## Comments

- 2026-12-05 (with the user): Google Calendar removes a series' Exceptions when its start time changes, and brings a cancelled Occurrence back when the series moves by 15 minutes (tested by the user); FreeCal follows, with 258's choice to keep Exceptions as single Events. Considered: moving by the first Occurrence's shift (today, 253's fault), and pairing an Occurrence before and after by its number in the series, which moves with a change of start but pairs the wrong ones after a change of rule and needs two rules. Strongest con, accepted: a small change of the series' time ends every Exception's link to the series, and brings every cancelled Occurrence back.
- 2026-12-05 (with the user): an Exception whose time changes can't change all events. Considered: its new Occurrence looked up where the user put it, which in a monthly or yearly rule moved across the end of a month finds none and puts the event being changed into 258's question; today's shift of its recurrence ID, which deletes it there without a word; no "all events" for an Exception at all, which also forbids harmless title changes. Strongest con, accepted: dragging an Exception offers no "all events" while its neighbour does; "this and following events" splits the series instead, which is mostly what is meant.
- 2026-12-05 (with the user): how the series moves for all events, by the changed Occurrence's shift with the rule's days moved along, stays as today: a monthly series from the 1st with an Occurrence moved to 31 May repeats on the 30th.
- 2026-12-05 (with the user), replacing the two comments above: as in Google Calendar, which changes the day of a whole series only from its first Occurrence, and removes all Exceptions, the edited one too, when an Exception's time changes for all events. So the month-length case can't arise and the series moves for all events only by a time of day; the refusal for an Exception's time goes. The edited Exception is removed even where the user keeps the others, so it never shows twice beside the series' Occurrence. Strongest con, accepted: to move a weekly series from Mondays to Tuesdays the user opens its first Occurrence, maybe months back, or splits it with "this and following events".
- 2026-12-08 (with the user, grilling on broken server shapes): an Exception naming no Occurrence is decided by the same rule as the others on a change of timing, and kept by any other change (Q35; ADR 0022).
- 2026-12-09 (with the user, from the third P2 `/simplify`): the shared conform step added here, as `carry_exceptions` becomes it after this ticket. Strongest con, accepted: it is still a call each path that changes the start must make; 264's check at the Snapshot Writer catches one that doesn't.
- ~~2026-12-10 (from 261): the bullet "After an edit no details open (261), so no step needs to find where the changed Occurrence went" holds for the editor only. A drag still reads where the moved Occurrence went: open details or an open editor follow it (`WindowModel::rekey`), from the Occurrence `reschedule_occurrence` returns, so `now_at` (`core/src/event/scope.rs`) stays and 259 keeps it working for the Occurrences it moves.~~ Struck by 261 (2026-12-10): the user reversed it; a drop while a dialog is open is refused and the edits return nothing, so no step needs to find where the changed Occurrence went.
