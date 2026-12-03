# 252: An Occurrence in the skipped hour is found by a recurrence ID in another zone

**What to build:** from the review of 237; the fault is older. A Recurring Event daily at 02:30 in `Europe/Berlin` has an Occurrence on 29 March 2026, when 02:30 doesn't exist. FreeCal shows it at 03:30, and its Normal Form is the rule's own wall time, `2026-03-29T02:30:00`. Another program may name it in UTC: `EXDATE:20260329T013000Z`. The step that computes a Normal Form (`in_normal_form`, `core/src/event/recurrence_id.rs`) turns that instant into the wall time `03:30`, which the rule never gives.

Seen on 255442c, through an import:

- `EXDATE:20260329T013000Z`: the cancelled Occurrence is shown, with no failure. The same `EXDATE` written as `TZID=Europe/Berlin:20260329T023000` cancels it.
- `RECURRENCE-ID:20260329T013000Z`: the Occurrence is shown at 03:30 beside its Exception, which counts as an Event of its own.

A recurrence ID or an excluded date in another zone gets the Normal Form of the Occurrence at its instant, also where that Occurrence's wall time is in the skipped hour. One rule for the reader, the comparison and the window's keys. To settle in triage: whether the Normal Form takes the Repeat Rule as well as the times, or a wall time the rule gives is asked for only when the instant follows a skipped hour.

Spec: "Untrusted content". ADR 0007. ADR 0012. ADR 0021. Layout: "By phase", "Not scheduled", 252.

**Blocked by:** 257

**Status:** needs-triage

**Effort:** S

- [ ] An imported `EXDATE` in UTC, and one in a third zone, cancels the Occurrence in the skipped hour (test through the core interface, written first and failing)
- [ ] An imported Exception whose recurrence ID is in UTC replaces that Occurrence (test as above)
- [ ] With an hourly rule, whose Occurrences at 02:30 and 03:30 are at one instant that day, the outcome is decided and tested
- [ ] A recurrence ID at 03:30 of a Recurring Event whose rule gives 03:30 is unchanged
- [ ] ADR 0012 says what the Normal Form is in the skipped hour

## Comments

- From the review of 237. Strongest con: the Normal Form needs only the Recurring Event's times today; asking the rule makes every computation of one depend on the rule, for an Occurrence between 02:00 and 03:00 on one day a year.
- 2026-12-03 (with the user): runs after 257. Since ADR 0022 the conversion runs only when a recurrence ID or an `EXDATE` comes in, where the repeat rule is at hand, so the strongest con above mostly goes. Where this ticket says Normal Form, read the stored form; the decisions to settle stay open.
