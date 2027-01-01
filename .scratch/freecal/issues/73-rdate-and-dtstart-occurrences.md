# 73: Extra dates of Recurring Events: `RDATE`, and a first start off the rule

**What to build:** A Recurring Event's Occurrences are its whole RFC 5545 recurrence set: `DTSTART`, the starts its `RRULE` gives and its `RDATE` dates, less its `EXDATE` dates. Import carries `RDATE`, and the start of the Event is always its first Occurrence, even when the rule wouldn't give it.

**Blocked by:** 84, 186

**Status:** ready-for-agent

**Effort:** M

**Version:** unassigned

- [ ] Import keeps `RDATE` (dates, date-times in any zone, and comma-separated lists, as `EXDATE` does) as extra Occurrences, as a managed field of the Entry Version, in its own column like `exdates`. Until this ticket an `RDATE` sits among the Unimplemented Fields (ticket 186) and is written back untouched. A migration, in Rust, moves it from the tree to the column in every Entry Version (ADR 0017), from its `ical:` name or from its neutral name if ticket 210 gave it one; the reader and the writer (tickets 175 and 176) then read and write the column, so CalDAV and export carry it
- [ ] An Event with `RDATE` and no `RRULE` is a Recurring Event: today it imports as its first Occurrence only
- [ ] An `RDATE` with `VALUE=PERIOD` gives an Occurrence with that period's own length; every other extra Occurrence lasts as long as the Event, as rule Occurrences do
- [ ] The start of a Recurring Event is always its first Occurrence (RFC 5545, 3.3.10: "The DTSTART property value always counts as the first occurrence"), and it counts toward `COUNT`. Today the `rrule` crate leaves out a start its rule wouldn't give, so `DTSTART` on a Tuesday with `FREQ=WEEKLY;BYDAY=MO;COUNT=3` shows three Mondays and no Tuesday; Google Calendar, Apple Calendar and Thunderbird show the Tuesday
- [ ] Extra dates are cancelled and changed like other Occurrences: deleting one adds it to `exdates`, and an imported `RECURRENCE-ID` can name one
- [ ] The derived bounds (`start_utc`/`end_utc`) include the extra dates, so a date after the rule's last start still shows in its range
- [ ] An Event with extra dates reads as a custom rule in the editor and details ("by further rules"); editing its repeat keeps them, and removing its repeat drops them
- [ ] Every stored date is untrusted: an unreadable one is skipped, and the hostile test Event's fields still go through unchanged
- [ ] Core tests for every point above, and a frontend test that an Occurrence on an extra date opens and deletes like any other

Out of scope: splitting extra dates when a Recurring Event is split at an Occurrence (ticket 08). The editor never sets extra dates.

## Comments

- 2026-10-18: Ticket 07 dropped `RDATE` on import, and found the first-start gap while checking which parts of RFC 5545's recurrence FreeCal reads. Both belong together: the recurrence set is built from the same parts, and the `rrule` crate's `RRuleSet` takes `rdate`s.
- 2026-10-18 (from ticket 08): Splitting a Recurring Event lives in `following` in `core/src/scope.rs`: it ends the rule with `recurrence::rule_until` and splits `exdates` with `recurrence::exdates_where`. Extra dates split the same way there, and "all" moves them with `recurrence::moved_id` as it moves `exdates`.
- 2026-10-24: Blocked by 84 after an architecture review: the rule and scope changes go into the core's Event module (tickets 83 and 84) rather than the six places that rebuild a Recurring Event today.
- 2026-11-16: Reworded from the triage against ADRs 0017 to 0020. The hash clause is gone with the Change Journal. Until this ticket is built `RDATE` is an Unimplemented Field; the ticket moves it to a column. Writing it on export is no longer out of scope, as the export uses the same writer (ticket 09). Blocked by 149 as well.
- 2026-11-28: References in the body renumbered for the redesign (new tickets 173 to 214). Comments above this one cite the old numbers; `redesign-plan.md`, "Old tickets in scope", maps them.
- 2026-11-30 (from the discussion of 235): a floating `RDATE` of a floating Event must move with its Pinned Zone, as its start does. Store the column as `exdates` is stored, as wall times in the Normal Form, so that pinning to another zone moves them with no rewrite; an `RDATE` with a `TZID` or in UTC in a floating Event is untrusted content and is converted on read. Moving `RDATE` to the column also removes the type mismatch noted in 186's comment of today for `RDATE`.
- 2026-12-06 (with the user, from the discussion of repairing broken Server Objects in the Sync Engine): the `RDATE` column is stored as `exdates` is, sorted without repeats and split and joined by one module only (as `event/excluded_dates.rs` does). The Event Schedule builds the whole recurrence set once when the row is read: the `rrule` crate's `RRuleSet` with the rules, `RDATE`s, `EXRULE`s (ticket 74) and `EXDATE`s. A Recurring Event is then one with an `rrule` or an `RDATE`: code that asks whether an Event has a rule to mean "repeats" asks for the recurrence set instead. The Sync Engine's repair of an Exception that names no Occurrence of its Recurring Event (planned) doesn't wait for this ticket: until it is built, an Exception on an `RDATE` or on a `DTSTART` the rule doesn't give looks unfitting and is split off and sent; accepted as a rare case while no real Local Store exists.
- 2026-12-08 (with the user, grilling on broken server shapes): the planned repair is dropped (ADR 0022). Until this ticket is built, an Exception on an `RDATE` or on a `DTSTART` the rule doesn't give counts as one naming no Occurrence: it belongs to its Recurring Event and shows at its own time, and only a change of the series' timing asks about it (258). Nothing is sent.
- 2027-01-01 (with the user, from 186's question): until this ticket, 186 rewrites a floating `RDATE` in the Unimplemented Fields into the Pinned Zone where an edit gives a pinned Event's times their zone. Once `RDATE` is a column of wall times, that code goes for `RDATE`; it stays for a rule FreeCal can't expand.
