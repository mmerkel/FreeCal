# 278: A change to or from all-day ends every Exception's Occurrence

**What to build:** decided with the user on 2026-12-13. A Recurring Event made all-day, or made timed again, keeps no Exception and no Excluded Date, as a change of its time doesn't (ADR 0022, 259). Today each keeps its Occurrence where the changed series has one on the date of its original start, re-formed from a time to a date (`Scope::fates`, `core/src/event/scope.rs`; `Loaded::conform_exceptions`, `core/src/event/mod.rs`).

- **Why:** an all-day Occurrence's start is a date, not 09:00, so under ADR 0022's rule ("stays where the changed rule gives an Occurrence with that start") none stays. It leaves no series with timed Exceptions beside all-day Occurrences, no choice of the zone a time's date is taken in, and no re-form from the user's change of kind: two Exceptions can no longer take one day (277's collision).
- **What the user sees:** the scope question counts the Exceptions with values of their own for 258's choice (removed or kept as single Events) and says how many cancelled Occurrences come back, as for a change of the time.
- **What stays:** an incoming Exception is still put into its Recurring Event's form on arrival, a date beside an all-day start (ADR 0022); a change of time zone keeps the Exceptions whose instant the series still has.
- **ADR 0022** amended (line 16, "A change of a Recurring Event's timing keeps what still fits"): a change of kind, to or from all-day, ends every Exception's Occurrence. Ticket 259's parenthesis "a date beside an all-day start" then holds for incoming ones only.
- **Tests that use all-day as their re-form** move to a change of time zone: `the_servers_version_of_an_exception_re_formed_by_an_unsent_change_is_the_same_event` (`core/tests/caldav_sync.rs`, 270) and any in `core/tests/recurrence_scopes.rs`.

Spec: US-42, US-43; "Recurrence". ADR 0022.

**Blocked by:** 270

**Status:** ready-for-agent

**Effort:** S

- [ ] A weekly Event at 09:00 with an Exception that has its own title and an Excluded Date, made all-day for "all events": the core counts the Exception for 258's question and one cancelled Occurrence that comes back; the Exception is removed or kept as a single Event as the user chose (test through the core interface, written first and failing)
- [ ] The same from all-day to 09:00
- [ ] "This and following events" to all-day: only those from the changed Occurrence on
- [ ] An Undo of the change brings the Exceptions and the Excluded Date back
- [ ] ADR 0022 amended; the re-form tests changed to a change of time zone

## Comments
- 2026-12-15 (from the review of 270): the Undo's box also needs an Exception whose recurrence ID names no Occurrence (a series at 18:00, an Exception of 12 October 08:00): today Ctrl+Z after the change to all-day brings it back at 18:00, in place of the series' own Occurrence. With every Exception ended it must come back at 08:00.
- 2026-12-15 (with the user, from the discussion of 277): no longer a condition for 277, which answers the Undo bug for every path; it stays for what it means for the user. Run it before 277 all the same, so that 277 changes the tests once.
