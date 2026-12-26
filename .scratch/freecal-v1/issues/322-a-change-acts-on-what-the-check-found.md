# 322: A change acts on what the one check found

**What to build:** From the review of 321. Every change and count now goes through the one check of the Occurrence Reference it is handed (`Opened::find_as_read`, `core/src/event/mod.rs`), which works out what the identity names at the reference's Snapshot (`Opened::named`). After it, a change works out the same again from the Event as it is, with refusals of its own that the check has made unreachable:

- `Target::of` (`core/src/event/scope.rs`) refuses with `OccurrenceNotFound` ("the event no longer has that date") an Exception that isn't the one opened, a missing Exception without a Recurring Event, a recurrence ID in another form (`original_start_named`) and a recurrence ID the rule doesn't give with no Exception at it;
- `Loaded::reshape` refuses a missing slot in "this and following events" the same way;
- `Opened::load_occurrence_as_read` and `cancel_occurrence` hold the same as `unreachable!` and `expect`;
- the counts keep `Option<ExceptionCounts>`, whose `None`, a single-kind Exception, the check stops first (decision 4 of 321), and the window handles a `null` nothing sends.

So two places judge a reference, and a bug would show the user "the event no longer has that date" instead of stopping FreeCal. Following "Invariants" in `CODING_STANDARDS.md`, a type holds it: the check hands the change what the identity named (the Occurrence of the rule with its times and original start, or the Exception), and `Target` is built from that, so the change can't name an Occurrence the check didn't find. Where a Stale Edit is saved over a later change ("Save mine anyway"), the change still acts on the Event as it is now: what is refused there is a change since, not a call the window never makes, and stays a refusal.

Spec: "Creating and editing Events". ADRs 0020, 0021, 0022. Layout: "By phase", 321.

**Blocked by:** 321

**Status:** needs-triage

**Effort:** M

- [ ] The one check hands a change or a count what the identity named, and `Target` is built from it; `Target::of`'s and `reshape`'s `OccurrenceNotFound` for a reference judged as read go
- [ ] The `unreachable!` in `Opened::load_occurrence_as_read` and the `expect` in `cancel_occurrence` go, a type holding what they assert
- [ ] `exception_counts` and `reschedule_exception_counts` give `ExceptionCounts`, not an `Option`; the window's handling of `null` goes
- [ ] The tests through the core interface for each way in stay green; no test changes what it asserts

## Comments

2026-12-26: From the review of 321. Strongest con: churn in the change paths (`event/scope.rs`) for refusals no call reaches today, just before 306, 311 and 301 write on the same paths; it could instead be folded into the `/simplify` after 310.
