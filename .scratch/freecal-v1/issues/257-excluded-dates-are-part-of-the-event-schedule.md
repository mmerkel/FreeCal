# 257: Excluded dates are wall times in the Event Schedule

**What to build:** decided with the user on 2026-12-03 (ADR 0022). Excluded dates are a set of Normal Forms beside the Event Schedule (`ExcludedDates`, `core/src/event/excluded_dates.rs`). A Normal Form doesn't record which Recurring Event it was computed against, and a stored date beside a timed start reads as midnight and cancels nothing, with no failure (ticket 254).

- The excluded dates are a private set of wall times in `EventSchedule` (`core/src/event/schedule.rs`), beside the times and the rule, midnight for an all-day Event. Their zone and kind are those of the Event's times. They can be set only together with the times they belong to, and an Event that doesn't repeat has none.
- The stored text stays as it is: `2026-10-12T10:00:00`, or `2026-10-12` for an all-day Event, without a zone.
- Reading an Event Version whose excluded dates are of another kind than its start, or that has some without a repeat rule, is a Local Store Malfunction, as one that doesn't read is.
- `NormalForm` goes: the repeat rule's steps (`core/src/event/rule.rs`) take the wall time a `RecurrenceId` gives against the Recurring Event's times (256), and the window gets an Occurrence's recurrence ID in its one form.

Spec: "Untrusted content". ADR 0022; ADR 0021 (case 1). Layout: "By phase", P2, 257.

**Blocked by:** 256

**Status:** ready-for-agent

**Effort:** M

- [ ] A stored date beside a timed start, and a stored time beside an all-day start, stop FreeCal with a Malfunction line naming the Stored Row and the field (test written first and failing)
- [ ] The Store Check reports such an Event Version, ended ones included
- [ ] No code can make an Event whose excluded dates are of another kind than its start, or an Event that doesn't repeat with excluded dates
- [ ] An `EXDATE` in UTC, in a third zone, as a date and without a zone cancels its Occurrence, and is written back beside its start in the form RFC 5545 asks for
- [ ] An Occurrence the window names by its recurrence ID can be changed, moved and deleted, for a timed and an all-day Recurring Event
- [ ] No `NormalForm` in `core/`; `GLOSSARY.md` loses Normal Form

## Comments

- 2026-12-03 (with the user): replaces ticket 254 and ends the `NormalForm` type of 237. Excluded dates with their zone, as recurrence IDs, were weighed and rejected: the zone would be repeated in every entry. Strongest con, accepted: a wall time is a general type, so code inside the Event Schedule and the repeat rule could take an Occurrence's original start for another wall time.
