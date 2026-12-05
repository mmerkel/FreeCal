# 259: A change of a Recurring Event's timing keeps Exceptions and Excluded Dates by their original start

**What to build:** decided with the user on 2026-12-05, replacing 253. A change of a Recurring Event's start, time zone or repeat rule ("all events", "this and following events") moves each Exception's recurrence ID and each Excluded Date by as many days and hours as its first Occurrence moved (`moved_normal_form`, `moved_dates`, `core/src/event/rule.rs`; `all`, `following`, `carry_exceptions`, `core/src/event/scope.rs`). With a monthly or yearly rule the others move by another number of days, and a moved one names no Occurrence: a cancelled Occurrence comes back, an Exception is deleted without a word.

Nothing is moved by arithmetic any more, as with Google Calendar:

- Each Exception and Excluded Date keeps its original start, put into the changed Recurring Event's form as an incoming one is (ADR 0022: a new zone by its instant, a date beside an all-day start). It stays where the changed rule gives an Occurrence with that start, and its Occurrence is gone otherwise.
- So a move of the time, even by 15 minutes, leaves no Exception its Occurrence; a daily rule moved by a day keeps those on days the series still has; a new rule keeps those it still gives, as today.
- Exceptions with values of their own whose Occurrence goes are removed or kept as single Events, as the user chooses (258). Others go. An Excluded Date whose Occurrence goes is dropped, and the cancelled Occurrence comes back.
- The scope question says so, through `t`, in a line without a checkbox, e.g. "1 cancelled event comes back", counted by the core by the same step that drops them.
- An Exception that stays keeps its own start and end (see 260).
- The CalDAV sender pairs the Server Object's Exceptions with the changed ones by the same step (`moved_with`, `core/src/event/mod.rs`), if 187 and 189 have left it.
- A change of an Exception's time isn't offered for "all events", only for "this event" and "this and following events", where the Exception becomes the new series' first Occurrence; the core refuses it too. Its title, location or description can still be changed for all events, as its original start stays. The question says why the choice is missing, through `t`, e.g. "A changed event moved on its own can't move all events" (a proposal).
- After a change for all events, the window selects the Occurrence of the changed series that starts where the user put the changed one, otherwise the first, as today (`now_at`).
- `moved_dates` and `moved_normal_form` go.

Spec: US-42, US-43; "Recurrence". ADR 0022. ADR 0021. Layout: "By phase", P2, 259.

**Blocked by:** 258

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
- [ ] A change of an Exception's time for "all events" is refused by the core and not offered by the question; a change of its title for all events is offered and done; for "this and following events" the Exception is the first Occurrence of the new series, with its own values
- [ ] An Undo brings back the Exceptions and Excluded Dates as they were

## Comments

- 2026-12-05 (with the user): Google Calendar removes a series' Exceptions when its start time changes, and brings a cancelled Occurrence back when the series moves by 15 minutes (tested by the user); FreeCal follows, with 258's choice to keep Exceptions as single Events. Considered: moving by the first Occurrence's shift (today, 253's fault), and pairing an Occurrence before and after by its number in the series, which moves with a change of start but pairs the wrong ones after a change of rule and needs two rules. Strongest con, accepted: a small change of the series' time ends every Exception's link to the series, and brings every cancelled Occurrence back.
- 2026-12-05 (with the user): an Exception whose time changes can't change all events. Considered: its new Occurrence looked up where the user put it, which in a monthly or yearly rule moved across the end of a month finds none and puts the event being changed into 258's question; today's shift of its recurrence ID, which deletes it there without a word; no "all events" for an Exception at all, which also forbids harmless title changes. Strongest con, accepted: dragging an Exception offers no "all events" while its neighbour does; "this and following events" splits the series instead, which is mostly what is meant.
- 2026-12-05 (with the user): how the series moves for all events, by the changed Occurrence's shift with the rule's days moved along, stays as today: a monthly series from the 1st with an Occurrence moved to 31 May repeats on the 30th.
