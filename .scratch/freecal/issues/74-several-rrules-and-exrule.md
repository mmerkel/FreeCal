# 74: Several `RRULE`s and `EXRULE` on one Recurring Event

**What to build:** A Recurring Event from a file can have several `RRULE` lines and `EXRULE` lines (RFC 2445 allows both; RFC 5545 deprecates them, but older files and some servers still write them). Its Occurrences are the starts every `RRULE` gives, less those any `EXRULE` gives. Today only the first `RRULE` is read and `EXRULE` is ignored, so Occurrences go missing or show although they were cancelled.

**Blocked by:** 84, 186

**Status:** ready-for-agent

**Effort:** M

**Version:** unassigned

- [ ] Import keeps every `RRULE` and every `EXRULE` of an Event as managed fields of the Entry Version. Until this ticket the further `RRULE`s and the `EXRULE`s sit among the Unimplemented Fields (ticket 186) and are written back untouched. A migration, in Rust, moves them from the tree to their columns in every Entry Version (ADR 0017); the reader and the writer (tickets 175 and 176) then read and write the columns, so CalDAV and export carry them
- [ ] Occurrences are the union of every `RRULE`'s starts with the Event's start (ticket 73), less every `EXRULE`'s starts and the `EXDATE`s; a start two rules give is one Occurrence
- [ ] `COUNT` and `UNTIL` work per rule, as RFC 2445 defines them; the derived bounds (`start_utc`/`end_utc`) are open-ended when any `RRULE` is
- [ ] Each rule is untrusted on its own: an `RRULE` FreeCal can't read is dropped and the others are kept; an `EXRULE` FreeCal can't read cancels nothing. The walk stays capped (`MAX_COUNTED`) across all rules together
- [ ] Such an Event reads as a custom rule in the details ("Repeats by a custom rule"). Choosing a repeat in the editor replaces every rule and `EXRULE` with the one chosen, and the editor's custom note says so
- [ ] Core tests for every point above, including a hostile stored rule list

Spec: "Untrusted content". ADR 0017.

## Comments

- 2026-10-18: Found while checking which parts of RFC 5545's recurrence FreeCal reads (after ticket 07). The `rrule` crate's `RRuleSet` takes several `rrule`s, and `exrule`s behind its `exrule` feature.
- 2026-10-24: Blocked by 84 after an architecture review: the rule and scope changes go into the core's Event module (tickets 83 and 84) rather than the six places that rebuild a Recurring Event today.
- 2026-11-16: Reworded from the triage against ADRs 0017 to 0020. The hash clause is gone with the Change Journal. Until this ticket is built the further rules are Unimplemented Fields; the ticket moves them to columns. Writing them on export is no longer out of scope, as the export uses the same writer (ticket 09). Blocked by 149 as well.
- 2026-11-28: References in the body renumbered for the redesign (new tickets 173 to 214). Comments above this one cite the old numbers; `redesign-plan.md`, "Old tickets in scope", maps them.
- 2026-12-06 (with the user, from the discussion of repairing broken Server Objects in the Sync Engine): the rules stay in one column, `rrule` (NULL for an Event that doesn't repeat), holding every `RRULE` sorted, without repeats, one per line; a line break can't occur inside a rule, as `RepeatRule::build` (`event/rule.rs`) accepts only letters, digits and `= ; , + -`. `EXRULE`s go into a new column `exrule` of the same form. One module splits and joins both, as `event/excluded_dates.rs` does for the excluded dates. The rules stay in the times Field Group, compared as their stored text, so the server's order of the rules is no change; FreeCal sends them back sorted, which is harmless as they form a union. Rejected: a child table of rules per Event Version (several inserts per write, joins in the comparison, the Store Check, the drop and the read-back, and no constraint that a version's list is complete); a JSON array (a second encoding in one column). Several rules can't in general be fused into one `RRULE` (different `FREQ` or `INTERVAL`, `COUNT` per rule, `EXRULE` a set difference), so no such repair is planned. The Sync Engine's repair of Exceptions that name no Occurrence (planned) doesn't wait for this ticket: until it is built, an Exception on an Occurrence of a second `RRULE` looks unfitting and is split off and sent; accepted as a rare case.
- 2026-12-08 (with the user, from ticket 193's change): each `RRULE` also gets one text form: its parts in a fixed order, and `UNTIL` in the form RFC 5545 asks for its start's kind (a date for an all-day start, UTC for a start in a zone). A server that reorders a rule's parts then changes nothing. Not needed for 193: without it, such a server costs an Incoming Sync Snapshot after each write of that Event, and an Undo that may ask first.
- 2026-12-08 (with the user, grilling on broken server shapes): the planned repair is dropped (ADR 0022). Until this ticket is built, an Exception on an Occurrence of a second `RRULE` counts as one naming no Occurrence: it belongs to its Recurring Event and shows at its own time, and only a change of the series' timing asks about it (258). Nothing is sent.
