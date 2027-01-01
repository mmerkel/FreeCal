# 345: A rule FreeCal can't expand follows a change to or from all-day

**What to build:** An Event with a repeat rule FreeCal can't expand keeps the rule, with its `EXDATE`s, among its Unimplemented Fields (ADR 0017). When the user makes such an Event all-day, or gives an all-day one a time, the rule's `UNTIL` and the `EXDATE`s keep their old form, which breaks RFC 5545 (3.3.10, 3.8.5.1): they must be dates beside a date and times beside a time. This is Conformance Breach 6 (`.scratch/freecal/conformance.md`).

- The edit puts them into the form of the new start, where it carries the Unimplemented Fields (`core/src/event/carry/`), as 186 does for floating times: a time becomes its date in the Event's zone; a date becomes that date at the Event's new start time.
- An `UNTIL` that becomes a time is UTC beside a start with a zone, and still allows the last day it named, as for a rule FreeCal expands (`core/src/event/rule.rs`).
- A value that doesn't read stays as it is, with a Log line, as in 186.

Spec: "Untrusted content". ADRs 0007, 0017.

**Blocked by:** 186

**Status:** needs-triage

**Effort:** S

**Version:** 0.4

- [ ] A timed Event, pinned or not, with a rule FreeCal can't expand, changed to all-day, has its `UNTIL` and `EXDATE`s as dates
- [ ] An all-day Event with such a rule, given a time, has them as times, the `UNTIL` in UTC
- [ ] The Store Check finds an `UNTIL` or `EXDATE` of a kept rule of another kind than its start, where FreeCal made it, or the ticket says why it can't tell
- [ ] Conformance Breach 6 is struck

## Comments

- 2027-01-01: From the review of 186. Strongest con: code for a rare case, an Event whose rule FreeCal can't expand and whose kind the user changes, on top of 186's for floating times.
- 2027-01-01: ticket 350 (0.4) is about the same Events: a hint that they repeat, and the rule adopted where an edit makes it readable. This ticket's change of form comes before that question.
- 2027-01-01, the user: into 0.4, beside 350 (first put into 0.1, by a misunderstanding of what it is about).
