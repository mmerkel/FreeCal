# 262: "All events" makes the series what the changed Occurrence is

**What to build:** decided with the user on 2026-12-05. A change of an Occurrence for "all events" or "this and following events" gives the series only the fields the user changed in this edit (`Changes::of`, `core/src/event/scope.rs`). An Exception's own values that the user didn't touch, as its own location, are lost where 259 removes it, and stay on that day only otherwise.

- A change for all events, or for this and following events, gives the series every value of the changed Occurrence as the user leaves it: title, location and description, those the Exception had of its own too. Its time moves the series by the change the user made, as 259 allows.
- For an Occurrence that isn't an Exception nothing changes: its values are the series'.
- Where the series takes a value the user didn't change in this edit, the question says so in a line without a checkbox, through `t`, e.g. "All events take this event's location", naming the fields (a proposal). The fields come from the core, by the comparison that finds an Exception's values of its own (`differs`).
- 260's "Also change …" names the fields in which the series changes, those the line names too.

Spec: US-42, US-43; "Recurrence". Layout: "By phase", P2, 262.

**Blocked by:** 260

**Status:** ready-for-agent

**Effort:** S

- [ ] An Exception with its own location "Room 3", its title changed for all events: every Occurrence has the new title and "Room 3" (test through the core interface, written first and failing)
- [ ] The same Exception dragged to another time for all events: the series has its title and location at the new time, and the Exception is gone (259)
- [ ] The question shows the line naming the location, and none for a plain Occurrence or where the Exception has no values of its own
- [ ] "Also change …" names the title and the location
- [ ] An Undo brings back the series and the Exception as they were

## Comments

- 2026-12-05 (with the user): the series becomes what the user sees in the editor, so the edited Exception's own values aren't lost. Considered: no line, which spreads a value meant for one day to the whole series without a word; only the fields changed in the edit, as today, which loses the Exception's other values where 259 removes it. Strongest con, accepted: one more line in the question.
- 2026-12-05 (with the user): "this and following events" takes the changed Occurrence as its model too, as written.
