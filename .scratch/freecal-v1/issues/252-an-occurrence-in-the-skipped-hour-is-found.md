# 252: An incoming recurrence ID or Excluded Date names the Occurrence that starts at its instant

**What to build:** from the review of 237; the fault is older; decided with the user on 2026-12-05. A Recurring Event daily at 02:30 in `Europe/Berlin` has an Occurrence on 29 March 2026, when 02:30 doesn't exist. FreeCal shows it at 03:30, and its original start is the rule's own wall time, `2026-03-29T02:30:00`. Another program may name it in UTC: `EXDATE:20260329T013000Z`. The step that converts an incoming recurrence ID (`in_normal_form`, `core/src/event/recurrence_id.rs`, the stored form after 256 and 257) turns that instant into the wall time `03:30`, which the rule never gives.

Seen on 255442c, through an import:

- `EXDATE:20260329T013000Z`: the cancelled Occurrence is shown, with no failure. The same `EXDATE` written as `TZID=Europe/Berlin:20260329T023000` cancels it.
- `RECURRENCE-ID:20260329T013000Z`: the Occurrence is shown at 03:30 beside its Exception, which counts as an Event of its own.

A recurrence ID or an Excluded Date that comes in, from a file or a server, in another zone than its Recurring Event's start names the Occurrence the rule gives that starts at the same instant, and is stored as that Occurrence's original start. Found among the Occurrences, not converted: the walk is the one that finds an Exception's Occurrence (`occurrence_at`, `core/src/event/rule.rs`), up to its limit (`MAX_COUNTED`). Where two Occurrences start at that instant, as with an hourly rule at 02:30 and 03:30 that day, it names the one whose own wall time is the instant's. Where none does, it is converted as ADR 0022 says, and names no Occurrence.

Spec: "Untrusted content". ADR 0007. ADR 0022. ADR 0021. Layout: "By phase", P2, 252.

**Blocked by:** 257

**Status:** ready-for-agent

**Effort:** S

- [ ] An imported `EXDATE` in UTC, and one in a third zone, cancels the Occurrence in the skipped hour (test through the core interface, written first and failing)
- [ ] An imported Exception whose recurrence ID is in UTC replaces that Occurrence (test as above)
- [ ] An Incoming Sync does the same
- [ ] With an hourly rule, a recurrence ID at the instant of 02:30 and 03:30 names the Occurrence at 03:30
- [ ] A recurrence ID at 03:30 of a Recurring Event whose rule gives 03:30 is unchanged; one that names no Occurrence is stored as ADR 0022 says

## Comments

- From the review of 237. Strongest con: the Normal Form needs only the Recurring Event's times today; asking the rule makes every computation of one depend on the rule, for an Occurrence between 02:00 and 03:00 on one day a year.
- 2026-12-03 (with the user): runs after 257. Since ADR 0022 the conversion runs only when a recurrence ID or an `EXDATE` comes in, where the repeat rule is at hand, so the strongest con above mostly goes. Where this ticket says Normal Form, read the stored form; the decisions to settle stay open.
- 2026-12-05 (with the user): found among the Occurrences by instant; with two at one instant, the one whose own wall time matches. Strongest con, accepted: the Occurrence of an hourly rule in the skipped hour can't be named in UTC, only by its wall time in the Event's zone; and one beyond the walk's limit (`MAX_COUNTED`, 50,000 Occurrences: about 5.7 years of an hourly rule) names no Occurrence, as the window shows none there either.
