# 283: Cancelled Occurrences past the changed series' end are not counted as coming back

**What to build:** the scope question's line "N cancelled events come back" leaves out a cancelled Occurrence the changed series no longer reaches. Today one change of both the time (or to or from all-day) and the end of the repeat counts too many: a weekly Event at 09:00 on five Mondays from 5 October, with 19 October and 2 November cancelled, made all-day and shortened to two Occurrences, says two come back, though the new series ends on 12 October.

- **Where:** the step that shapes the changed Recurring Event (`Loaded::reshape`, `core/src/event/scope.rs`) counts a dropped Excluded Date when the old rule gave its Occurrence and the changed rule has the same frequency and interval (259, decision 3 as changed with the user on 2026-12-10). It doesn't ask about the changed rule's end, so its doc comment ("sees again") claims more than it does.
- **What changes:** only the count. Which Excluded Dates are dropped stays as ADR 0022 says.
- **To settle at triage:** what "reaches" means where the change also moves the series to another day or changes the weekdays. Proposal: a cancelled Occurrence counts when its original start's date isn't after the date of the changed series' last Occurrence. Its strongest con: a series moved later by a day or more can be one off at its last Occurrence.

Spec: US-42, US-43; "Recurrence". ADR 0022. Layout: "Not scheduled", 283.

**Blocked by:** none

**Status:** needs-triage

**Effort:** S

- [ ] The example above counts none, for a change to all-day and for a change of the time, with the end given as a count and as a date (test through the core interface, written first and failing)
- [ ] A series that still reaches one of the two counts one
- [ ] "This and following events" counts the same way
- [ ] A series whose end stays, or moves later, counts as today

## Comments

- 2026-12-15: From the review of 278. Strongest con: it corrects a number in a rare edit (timing and end changed at once), at the cost of one more condition in a count that already has two.
