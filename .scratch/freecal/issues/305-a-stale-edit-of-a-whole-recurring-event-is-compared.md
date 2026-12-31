# 305: A Stale Edit of a whole Recurring Event is compared

**What to build:** From the grilling after ticket 302 (with the user, 2026-12-22), after 304. A Recurring Event opened whole, edited or rescheduled through `edit_event` and `reschedule_event`, is compared rather than refused when stale, as 302 does for an Event alone: by `compare_event` (`core/src/comparison/mod.rs`) over the whole Calendar and UID, the editor's Snapshot as the base, the change (with the Exceptions it writes too) as ours, the current versions as theirs.

- **The three outcomes** of 302: saved combined, naming the later change's groups; refused with the clashing groups; refused "deleted meanwhile".
- **Save mine anyway** wins by the Field Groups (300).
- **Deleted meanwhile, save mine:** the series is made again from the change with its Exceptions as at the editor's Snapshot, under a new UID, in the Calendar the change names. This replaces 302's decision that it stays refused (superseded in the grilling).

Spec: US-156; "Creating and editing Events". ADRs 0019 ("A Stale Edit is no Conflict"), 0020 ("Where both changed"). Layout: "By phase", 305.

**Blocked by:** 304

**Status:** wontfix

**Effort:** M

- [ ] A stale edit of a whole Recurring Event touching other groups than a later change, to it or to an Exception, is saved combined and names the later groups (tests through the core interface)
- [ ] One clashing is refused with the clashing groups and writes nothing; "save mine" wins by the Field Groups
- [ ] One deleted meanwhile is refused "deleted meanwhile"; "save mine" makes the series again with its Exceptions as read

## Comments

2026-12-25: `wontfix`, from the Undo and Divergence decisions (`.scratch/freecal/later/undo-and-conflicts-decisions.md`; ADR 0020, "No Recurring Event is opened whole"). No Recurring Event is opened whole any more, so no Stale Edit of one is left to compare: ticket 315 takes over. The series is edited through "All events", a scoped change, compared by 306.
