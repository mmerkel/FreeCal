# 258: The scope question says how many changed events are removed

**What to build:** decided with the user on 2026-12-03. A change to a Recurring Event deletes each Exception whose Occurrence it no longer has (`Loaded::carry_exceptions`, `core/src/event/scope.rs`): all of them when the Event stops repeating, some when the new repeat rule or its end drops their Occurrences. That stays. But the question which Occurrences to change (`src/lib/ScopeDialog.svelte`) doesn't say so. Beside it stands "Also change the 3 events changed on their own", not ticked, which reads as if they would stay as they are.

- The question says, for the chosen scope, how many Exceptions with values of their own the change removes, e.g. "3 events changed on their own will be removed", and nothing where it removes none.
- The checkbox counts only those that stay, and isn't shown where none do in any scope.
- The number comes from the core, for the change the user made, by the same step that decides which Exceptions are carried over, so that the two can't differ. The Exception being changed isn't counted, as today.

Spec: US-42, US-43, US-45; "Recurrence". ADR 0021. Layout: "By phase", P2, 258.

**Blocked by:** 257

**Status:** ready-for-agent

**Effort:** S

- [ ] For an Event with three Exceptions that stops repeating, the core gives three removed and none that stay, for "all events"; for "this and following events", only those from the changed Occurrence on (test through the core interface, written first and failing)
- [ ] The same for a new repeat rule and a new end that drop some of them
- [ ] The number given equals the Exceptions with values of their own that the change then deletes
- [ ] The question shows the number for the chosen scope, through `t`, and the checkbox counts only those that stay
- [ ] A change that removes none shows the question as it is today
- [ ] An Undo brings the removed Exceptions back

## Comments

- 2026-12-03 (with the user): removing them was chosen over keeping each as a simple Event with a UID of its own: who makes a weekly Event a single one expects one Event to remain. Strongest con, accepted: a changed Occurrence with notes of its own is lost with the rest; the question says so and an Undo brings it back.
- 2026-12-03: no second question is added: choosing "all events" or "this and following events" is the confirmation. The example wording is a proposal.
