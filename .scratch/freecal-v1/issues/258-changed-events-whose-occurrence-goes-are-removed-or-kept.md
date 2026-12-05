# 258: The scope question asks whether changed events whose Occurrence goes are removed or kept

**What to build:** decided with the user on 2026-12-03. A change to a Recurring Event deletes each Exception whose Occurrence it no longer has (`Loaded::carry_exceptions`, `core/src/event/scope.rs`): all of them when the Event stops repeating, some when the new repeat rule or its end drops their Occurrences. The question which Occurrences to change (`src/lib/ScopeDialog.svelte`) doesn't say so, and beside it stands "Also change the 3 events changed on their own", not ticked, which reads as if they would stay.

- Where the change, in the chosen scope, drops the Occurrence of Exceptions with values of their own, the question shows a checkbox, ticked at first, e.g. "Remove the 3 events changed on their own". Ticked, they are deleted, as today. Not ticked, each becomes a single Event with a new UID and no recurrence ID, in the same Calendar, with its fields as they are, in the change's Snapshot.
- Exceptions without values of their own whose Occurrence goes are always deleted: kept, they would only be the Occurrence the user removed.
- An Exception whose recurrence ID named no Occurrence of the rule before the change, as one left behind by another client that changed the rule, isn't counted and isn't asked about: it stays as it is, its recurrence ID in the Recurring Event's new zone and kind (ADR 0022). Today any change of all Occurrences deletes it. Deleting the Recurring Event still deletes it.
- The checkbox "Also change the … events changed on their own" counts only those that stay, and is hidden where none do.
- The numbers come from the core, for the change the user made, by the step that carries the Exceptions over, so that the two can't differ. The Exception being changed isn't counted, as today; where its Occurrence goes, it is removed either way (259).

Spec: US-42, US-43, US-45; "Recurrence". ADR 0021. Layout: "By phase", P2, 258.

**Blocked by:** 257

**Status:** ready-for-agent

**Effort:** M

- [ ] For an Event with three Exceptions with values of their own that stops repeating, the core counts three whose Occurrence goes and none that stay, for "all events"; for "this and following events", only those from the changed Occurrence on (test through the core interface, written first and failing)
- [ ] The same for a new repeat rule and a new end that drop some of them
- [ ] Removed: the counted Exceptions are gone. Kept: each shows as a single Event at its own time, with its title, location and description, and none has the UID of the Recurring Event
- [ ] An Exception without values of their own whose Occurrence goes is deleted either way
- [ ] The number counted equals the Exceptions the change then deletes or keeps
- [ ] The question shows the checkbox for the chosen scope, through `t`, ticked at first; the other checkbox counts only those that stay; a change that drops none shows the question as it is today
- [ ] An Exception naming no Occurrence before the change is neither counted nor deleted, and keeps its fields; its recurrence ID follows a change of the Recurring Event's zone
- [ ] An Undo of either brings the Exceptions back as they were

## Comments

- 2026-12-03 (with the user): the user chooses, ticked removing them as Google does. Kept ones lose their link to the Recurring Event: a later change to it doesn't reach them. Strongest con, accepted: a change of the rule that drops some and keeps others shows two checkboxes in one question. Events with other attendees can't be changed (US-46), so no organiser's Event is split this way.
- 2026-12-03: the wording and the checkbox ticked at first are proposals.
- 2026-12-05 (with the user): since 259, a change of the start or time zone drops Occurrences too, so moves reach this question; 260 gives the checkbox the text "Remove the 3 events changed on their own that no longer fit the series" and makes "Also change …" ticked at first.
- 2026-12-03 (with the user): Exceptions naming no Occurrence are left out of the question, so that a Calendar with many of them, from a server, doesn't make every change ask about them. Strongest con, accepted: they keep showing as Events of their own however the rule changes, and only deleting the Recurring Event removes them.
