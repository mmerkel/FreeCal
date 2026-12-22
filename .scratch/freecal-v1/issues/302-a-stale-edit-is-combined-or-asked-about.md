# 302: A Stale Edit is combined, or asked about

**What to build:** From the grilling of 298 (with the user, 2026-12-22). A Stale Edit, a change handed an Occurrence Reference whose Occurrence Version is no longer current, is no longer refused whole (`CoreError::ChangedSinceRead`, 294 to 296): the core compares it by the Field Groups with the comparison Undo uses (`compare_event`, `core/src/comparison/mod.rs:215`), with the Occurrence Version as the base, the change as "ours" and the current versions as "theirs" (ADR 0019, "A Stale Edit is no Conflict"). It is never a Conflict and stores nothing beside the Snapshot it writes.

- **Three outcomes** for an edit, a reschedule or a move (`edit_event`, `reschedule_event`, 294):
  - **Combined:** the later change touched other groups. The combination is saved as a Snapshot of the user's own, as any edit, and the answer names the Field Groups the later change touched, for 291's toast.
  - **Refused, with the clashing Field Groups:** both changed the same group (by ADR 0020's rule, the times clashing with any group). Nothing is written. `ChangedSinceRead` carries the groups, for 291's Editor Notice.
  - **Refused, deleted meanwhile** (Q29): the Event, or the Occurrence, is gone. Nothing is written.
- **Save mine anyway (Q26 a):** the same call with the reference first read and a choice to win. It wins by the Field Groups (300); after "deleted meanwhile" it creates the Event again from the change, in the same Calendar, with a new Event Entry. Where the versions changed again since that reference, it is still the same comparison, so a newer change to other groups stays.
- **Deletes and counts** (295): a delete of an Event changed meanwhile is a clash with any group, refused as today with what changed; a count is read again. A delete of one already deleted is refused "deleted meanwhile". No "win" for a delete: the window asks again on the current state (301).
- **A wider scope** (296): the Event Fingerprint is the base of "this and following" and "all events"; a change to them where the fingerprint differs is compared per Occurrence by the same rule, with the Entry Versions the counts were made on. Where that isn't possible without the old Entry Versions at hand, it stays refused as in 296, and the report says so (decide while building; ask if it grows the ticket past one layer).
- **The interface:** the answer type of the change calls gains "combined, with the groups", `ChangedSinceRead` the clashing groups or "deleted"; regenerate the TypeScript types (`FREECAL_WRITE_TYPES=1 cargo test -p freecal-core`) and give the fake core its answers.

Spec: US-156; "Core application interface". ADRs 0019 ("A Stale Edit is no Conflict"), 0020 ("Where both changed"), 0021. Layout: "By phase", 302.

**Blocked by:** 296, 300

**Status:** ready-for-agent

**Effort:** M

- [ ] A Stale Edit touching other groups than the later change is saved combined, and the answer names the later change's groups (tests through the core interface)
- [ ] One touching the same group is refused with the clashing groups and writes nothing
- [ ] One on an Event deleted meanwhile is refused "deleted meanwhile"; "win" creates it again from the change
- [ ] "Win" keeps the later change's other groups (300's rule)
- [ ] Deletes and counts on a stale read are refused as before, with what changed
- [ ] The types regenerated and the fake core answering each outcome
- [x] The questions above decided and recorded here
