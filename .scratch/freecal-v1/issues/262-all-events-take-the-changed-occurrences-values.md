# 262: "All events" makes the series what the changed Occurrence is

**What to build:** decided with the user on 2026-12-05. A change of an Occurrence for "all events" or "this and following events" gives the series only the fields the user changed in this edit (`Changes::of`, `core/src/event/scope.rs`). An Exception's own values that the user didn't touch, as its own location, are lost where 259 removes it, and stay on that day only otherwise.

- A change for all events, or for this and following events, gives the series every value of the changed Occurrence as the user leaves it: title, location and description, those the Exception had of its own too. Its time moves the series by the change the user made, as 259 allows.
- For an Occurrence that isn't an Exception nothing changes: its values are the series'.
- Where the series takes a value the user didn't change in this edit, the question says so in a line without a checkbox, through `t`, e.g. "All events take this event's location", naming the fields (a proposal). The fields come from the core, by the comparison that finds an Exception's values of its own (`differs`).
- 260's "Also change …" names the fields in which the series changes, those the line names too.

Spec: US-42, US-43; "Recurrence". Layout: "By phase", P2, 262.

**Blocked by:** 260

**Status:** done

**Effort:** S

- [x] An Exception with its own location "Room 3", its title changed for all events: every Occurrence has the new title and "Room 3" (test through the core interface, written first and failing)
- [x] The same Exception dragged to another time for all events: the series has its title and location at the new time, and the Exception is gone (259)
- [x] The question shows the line naming the location, and none for a plain Occurrence or where the Exception has no values of its own
- [x] "Also change …" names the title and the location
- [x] An Undo brings back the series and the Exception as they were

## Comments

- 2026-12-05 (with the user): the series becomes what the user sees in the editor, so the edited Exception's own values aren't lost. Considered: no line, which spreads a value meant for one day to the whole series without a word; only the fields changed in the edit, as today, which loses the Exception's other values where 259 removes it. Strongest con, accepted: one more line in the question.
- 2026-12-05 (with the user): "this and following events" takes the changed Occurrence as its model too, as written.
- 2026-12-11 (/implement-redesign): Started from commit e85332d.
  - Decision, for review: the line is one wording for both scopes, "The series takes this event’s location" (`scope.ownValues.*`, `src/i18n/en.ts`), shown for "all events" and "this and following events", not for "this event". Strongest con: for "this and following events" "the series" means the new series from this Occurrence on, less plain than the ticket's "All events take …".
  - Decision, for review: where its Occurrence stays (a change of the title only), the changed Exception stays an Exception, as before, now with the series' title, location and description, so it may differ from the series in nothing. Strongest con: a stored Exception that changes nothing the user sees, kept in the Local Store and sent to the server.
  - Built: a change in a scope compares the title, location and description with the Recurring Event's, not the changed Occurrence's (`Loaded::changes`, `Changes::of` takes the values it compares with, `core/src/event/scope.rs`); the time is still the user's change of it. `ExceptionCounts` gains `own_values`: the fields the changed Exception has of its own (`own_fields`, the per-field part of `differs`) that the edit left as they were (`Changing::edited`); `taken` now names the fields in which the series changes. `ScopeDialog.svelte` shows the line through `t` for "all events" and "this and following events".
  - Tests rewritten to the target design, as they asserted the series keeps its title when the change starts from the renamed Exception: `editing_all_events_from_an_exception_gives_them_its_values` (was `…_changes_only_what_was_changed`), `moving_a_weekly_event_by_15_minutes_…`, `all_events_move_to_another_day_only_from_the_first_occurrence`, `moving_this_and_following_events_splits_the_recurring_event`, `exceptions_too_for_this_and_following_changes_only_those_from_it_on` (`core/tests/recurrence_scopes.rs`).
  - New terms (code only): **`ExceptionCounts::own_values`**, the changed Exception's values of its own, left as they were in the edit, that the series takes; **`own_fields`**, which of its title, location and description an Exception has of its own; **`Changing::edited`**, what an edit changes about the Occurrence itself.
  - Conformance Breaches: none.
- 2026-12-11 (with the user): both decisions approved. The changed Exception stays where its Occurrence stays, as it isn't always redundant: it can keep a time of its own the edit didn't change, and Unimplemented Fields of its own (ADR 0017). Considered: dropping it where it differs from the series in nothing, which needs its Unimplemented Fields stored to compare; a sweep of every Exception equal to its series. Strongest con, accepted: a stored Exception that changes nothing the user sees.
