# 258: The scope question asks whether changed events whose Occurrence goes are removed or kept

**What to build:** decided with the user on 2026-12-03. A change to a Recurring Event deletes each Exception whose Occurrence it no longer has (`Loaded::carry_exceptions`, `core/src/event/scope.rs`): all of them when the Event stops repeating, some when the new repeat rule or its end drops their Occurrences. The question which Occurrences to change (`src/lib/ScopeDialog.svelte`) doesn't say so, and beside it stands "Also change the 3 events changed on their own", not ticked, which reads as if they would stay.

- Where the change, in the chosen scope, drops the Occurrence of Exceptions with values of their own, the question shows a checkbox, ticked at first, e.g. "Remove the 3 events changed on their own that don't fit the new series" (wording agreed 2026-12-08). Ticked, they are deleted, as today. Not ticked, each becomes a single Event with a new UID and no recurrence ID, in the same Calendar, with its fields as they are, in the change's Snapshot.
- Exceptions without values of their own whose Occurrence goes are always deleted: kept, they would only be the Occurrence the user removed.
- An Exception whose recurrence ID names no Occurrence of the rule, as one left behind by another client that changed the rule, belongs to its Recurring Event until a change of its timing (ADR 0022, decided 2026-12-08). Whether it is counted depends on whether the change touches the start, time zone or repeat rule, not on Occurrences: a change that leaves all three keeps every Exception, these too, which count as having values of their own (260's "Also change …"); a change of any of them counts them with the Exceptions whose Occurrence goes, unless the new rule gives their start. Today any change of all Occurrences deletes them. Deleting the Recurring Event still deletes them.
- Deleting such an Exception alone deletes its row and adds no Excluded Date, as no Occurrence comes back. An edit started on it changes only it, with no scope question, as a change of its time has no Occurrence to measure from. The grid gives it its recurrence ID, so that it opens as an Exception of its Recurring Event.
- The checkbox "Also change the … events changed on their own" counts only those that stay, and is hidden where none do.
- The numbers come from the core, for the change the user made, by the step that carries the Exceptions over, so that the two can't differ. The Exception being changed isn't counted, as today; where its Occurrence goes, it is removed either way (259).

Spec: US-42, US-43, US-45; "Recurrence". ADR 0021. Layout: "By phase", P2, 258.

**Blocked by:** 257

**Status:** done

**Effort:** M

- [x] For an Event with three Exceptions with values of their own that stops repeating, the core counts three whose Occurrence goes and none that stay, for "all events"; for "this and following events", only those from the changed Occurrence on (test through the core interface, written first and failing)
- [x] The same for a new repeat rule and a new end that drop some of them
- [x] Removed: the counted Exceptions are gone. Kept: each shows as a single Event at its own time, with its title, location and description, and none has the UID of the Recurring Event
- [x] An Exception without values of their own whose Occurrence goes is deleted either way
- [x] The number counted equals the Exceptions the change then deletes or keeps
- [x] The question shows the checkbox for the chosen scope, through `t`, ticked at first; the other checkbox counts only those that stay; a change that drops none shows the question as it is today
- [x] An Exception naming no Occurrence is kept by a change of the title for all events, and counted in "Also change …"; a change of the time counts it with the ones whose Occurrence goes, and either removes it or keeps it as a single Event
- [x] Deleting an Exception naming no Occurrence alone adds no Excluded Date; an edit started on it asks no scope question and changes only it
- [x] An Undo of either brings the Exceptions back as they were

## Comments

- 2026-12-03 (with the user): the user chooses, ticked removing them as Google does. Kept ones lose their link to the Recurring Event: a later change to it doesn't reach them. Strongest con, accepted: a change of the rule that drops some and keeps others shows two checkboxes in one question. Events with other attendees can't be changed (US-46), so no organiser's Event is split this way.
- 2026-12-03: the wording and the checkbox ticked at first are proposals.
- 2026-12-05 (with the user): since 259, a change of the start or time zone drops Occurrences too, so moves reach this question; 260 gives the checkbox the text "Remove the 3 events changed on their own that no longer fit the series" and makes "Also change …" ticked at first.
- 2026-12-03 (with the user): Exceptions naming no Occurrence are left out of the question, so that a Calendar with many of them, from a server, doesn't make every change ask about them. Strongest con, accepted: they keep showing as Events of their own however the rule changes, and only deleting the Recurring Event removes them.
- 2026-12-08 (with the user, grilling on broken server shapes): reverses the comment above. An Exception naming no Occurrence belongs to its Recurring Event until a change of timing, and is then counted in this question; FreeCal makes none itself, as a merge never combines a Recurring Event with its Exceptions (ADR 0019). No repair on the server. Q35 to Q37 of that grilling; ADR 0022.
- 2026-12-10 (implementation): Started from commit 79b15043fd51467ffb13a7ddc470353fa79a2321.
  - Decision (approved by the user 2026-12-10): the counts take the change. `exception_counts` takes the draft and a new `reschedule_exception_counts` the shown times of a move, as `edit_occurrence` and `reschedule_occurrence` do, and both count by the step the write uses (`Loaded::reshape`, `Loaded::fates`). Strongest con: two interface functions where one was, each kept in step with its write, and each count a dry run of the change.
  - Decision (approved by the user 2026-12-10): the scope choice is one interface type, `ScopeChoice` (`scope`, `exceptions_too`, `remove_dropped`), in place of separate arguments; a struct, not an enum carrying the checkboxes only for the scopes they apply to. Strongest con: the type allows answers that mean nothing ("This event" with either checkbox, "Also change …" where none stay), which the core ignores and the window tidies before sending.
  - Decision (approved by the user 2026-12-10, keeping `Option` over a named result, and no question over asking with "This event" and "All events" only): the counts are `None` where the change can only be to the Occurrence alone (an edit started on an Exception naming no Occurrence); the window then saves it as "This event" without asking, and the core changes such an Exception alone whatever scope it is given. Strongest con: the window must know that `None` means "This event".
  - Decision (approved by the user 2026-12-10, who asked that a greyed-out checkbox's words be greyed out too, now for every checkbox and radio, `.check` in `src/app.css`): "hidden where none do" is read per question, as the checkbox was before: each checkbox shows where any scope counts some, greyed out for a scope that counts none. Strongest con: in a question where only one scope has Exceptions that stay, "Also change …" shows greyed out for the other, not hidden.
  - Decision (approved by the user 2026-12-10): a change of timing is a change of the first start's date or wall time, time zone or all-day kind, or of the repeat rule in any way; a change of the end alone isn't. Strongest con: a new end of the series drops every Exception naming no Occurrence, one before the new end too (the user is asked about them).
  - Decision (changed by the user 2026-12-10): a kept single Event goes to the Calendar the change moves the series to, as it was among the events the user changed; "in the same Calendar" means the series'. Strongest con: "with its fields as they are" has one exception, the Calendar.
  - The test of the sync for an Exception naming no Occurrence (`one_that_matches_no_occurrence_stays_after_its_recurring_event_arrives`, `core/tests/caldav_sync.rs`) now expects it to carry its recurrence ID, as the grid gives it one.
  - New terms (code only): **Reshape**, what the Occurrences in a scope become; **Fate**, what a change makes of an Exception (`Stays`, `Dropped`, `Goes`); **Target**, whether an edit is to an Exception naming no Occurrence or to an Occurrence of the series; **ScopeExceptions**, a scope's counts of Exceptions that stay and that are dropped.
  - Conformance Breaches: none.
- 2026-12-10 (with the user, review of the decisions): the "Remove …" checkbox stays as built, shown only where a change drops Exceptions, which only a change of timing does; considered always removing them, with a line in the question saying so, which leaves no way to keep a session moved past a new end. "Also change …" showing for a change that touches none of the fields it carries goes in ticket 260.
