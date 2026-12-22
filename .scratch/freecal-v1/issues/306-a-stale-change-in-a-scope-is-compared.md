# 306: A stale change in a scope is compared

**What to build:** From the grilling after ticket 302 (with the user, 2026-12-22), after 305. A change to one Occurrence of a Recurring Event in a scope (`edit_occurrence`, `reschedule_occurrence`: "this event only", "this and following", "all events") is compared rather than refused when stale: the base is its reference's Snapshot (the editor's, or the grid's for a drag), the change as ours, the current versions as theirs, over the Event Entries the scope writes.

- **The counts:** the Scope Prompt's Snapshot says what the user agreed to. Decide while building, and name it for review: refuse where the Exceptions the change writes or removes differ from those at the Scope Prompt's Snapshot, and compare otherwise. Ask if it grows the ticket past one layer.
- **The three outcomes and "save mine"** as in 302 and 305; deleted meanwhile, "save mine" as 305 makes a series again, or as 302 an Event of its own for "this event only".
- **Deletes stay refused** with what changed, and a count is read again (295): no "win" for a delete.

Spec: US-156; "Creating and editing Events". ADRs 0019, 0020, 0022. Layout: "By phase", 306.

**Blocked by:** 305

**Status:** ready-for-agent

**Effort:** M

- [ ] A stale change in each scope touching other groups than a later change is saved combined and names the later groups (tests through the core interface)
- [ ] One clashing is refused with the clashing groups; "save mine" wins by the Field Groups
- [ ] One whose counts changed since the Scope Prompt's Snapshot is refused as decided, and writes nothing
- [ ] Deletes and counts on a stale read stay refused, with what changed

## Comments
