# 306: A stale change in a scope is compared

**What to build:** From the grilling after ticket 302 (with the user, 2026-12-22), after 311; rewritten 2026-12-25 for the Undo and Divergence decisions (`.scratch/freecal/later/undo-and-conflicts-decisions.md`). A change to one Occurrence of a Recurring Event in a scope (`edit_occurrence`, `reschedule_occurrence`, and their deletes: "this event only", "this and following", "all events") is a Stale Edit when its read is stale, compared through the Divergence call (311) rather than refused: Base the reference's Snapshot (the editor's, or the grid's for a drag), Ours the change, Theirs the current versions, over the Event Entries the scope writes, by the one merge (307, 308; ADR 0024).

- **Merged or asked:** without a Clash the scoped change and the later one are combined and saved, the answer naming what combined; with a Clash in the UID nothing of it is written, and the Divergences go through 311, every row preset and the clashing ones marked. A Recurring Event whose rule both changed, or one changed and the other changed an Occurrence, is a Repeat Rule Clash.
- **A stale delete** in a scope is compared too: against a change to what it deletes it is a Clash (deleted against changed); against nothing changed there, or a deletion meanwhile, it goes ahead.
- **The counts:** the Scope Prompt's Snapshot (304) says what the user agreed to. Decide while building, and name it for review: answer the Divergences where the Exceptions the change writes or removes differ from those at the Scope Prompt's Snapshot, and merge otherwise. Ask if it grows the ticket past one layer.
- **"This and following" is two UIDs** (the split): one Divergence per Calendar and UID (ADR 0024), the UIDs reported as one action for the presets.
- **Gone:** the refusal of a stale scoped change and of a stale delete with the touched groups (`touched_groups` where no caller is left), and "save mine" for a scope.
- The merge is automatic, always (ADR 0024); switching it off is ticket 328, which may assume nothing here beyond the comparison's rows.

Spec: US-156, US-157; "Creating and editing Events". ADRs 0019 ("Stale Edit"), 0020 ("No Recurring Event is opened whole"), 0022, 0024. Layout: "By phase", 306.

**Blocked by:** 311

**Status:** ready-for-agent

**Effort:** M

**Version:** 0.3

- [ ] A stale change in each scope touching other Field Groups than a later change is saved combined and names what combined (tests through the core interface)
- [ ] One clashing writes nothing and answers the Divergences; the second call writes the choices
- [ ] A stale split: one Divergence per UID, reported as one action
- [ ] One whose counts changed since the Scope Prompt's Snapshot answers as decided, and writes nothing until chosen
- [ ] A stale delete in a scope: a Clash against a change to what it deletes, carried out otherwise

## Comments

2026-12-25: rewritten from the Undo and Divergence decisions: compared through 311 in place of 302's three outcomes and "save mine"; deletes compared too, not refused; blocked by 311 in place of 305 (`wontfix`).

- 2026-12-31 (session 3 of the 0.1 plan): Not in 0.1 (`release-0.1.md`): every Stale Edit is refused (330), and the code that combined one is deleted (tag `design/before-0.1`). This ticket's "today" is that code; check its premises against 330 before starting. Whether it is built is decided after some weeks of daily use (ADR 0027).
