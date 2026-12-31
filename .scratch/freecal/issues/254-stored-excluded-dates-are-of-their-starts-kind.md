# 254: Stored Excluded Dates are of their start's kind

**What to build:** from the review of 237; the fault is older. A stored Excluded Date reads as a Normal Form (`NormalForm::read`, `core/src/event/recurrence_id.rs`) whatever its Recurring Event's start is. A date beside a start at 9:00 reads as midnight and cancels nothing, and a time beside an all-day start cancels nothing either: the cancelled Occurrence is shown, with no failure (ADR 0021). FreeCal writes none like it, as every Normal Form it makes is against the Recurring Event's times; only a Local Store changed or damaged outside FreeCal holds one. The Store Check's read-back finds it in a current Event Version, but FreeCal runs on.

Reading an Event Version whose Excluded Dates are of another kind than its start is a Local Store Malfunction, as an Excluded Date that doesn't read is. To settle in triage, by "Invariants" in `CODING_STANDARDS.md`: a `CHECK` on `event_version` can't look into the comma-separated text entry by entry, so recommended is a type: the Excluded Dates are private to the Event Schedule beside the rule (`EventSchedule`, `core/src/event/schedule.rs`), whose constructor refuses another kind, so a single Event has none either.

Spec: "Untrusted content". ADR 0012. ADR 0021 (case 1). Layout: "By phase", "Not scheduled", 254.

**Blocked by:** none

**Status:** wontfix

**Effort:** S

- [ ] A stored date beside a timed start, and a stored time beside an all-day start, stop FreeCal with a Malfunction line naming the Stored Row and the field (test written first and failing)
- [ ] No code can make an Event whose Excluded Dates are of another kind than its start
- [ ] The Store Check reports such a version, ended ones included

## Comments

- From the review of 237. Strongest con: it guards against a state no code of FreeCal writes, by a change to a type that every edit, the reader and the comparison build.
- 2026-12-03 (with the user): replaced by 257, which has its boxes.
