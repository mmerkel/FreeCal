# 309: One Event on both sides

**What to build:** From the Undo and Divergence decisions (2026-12-25, `.scratch/freecal/later/undo-and-conflicts-decisions.md`), after 308. Two cases where the merge meets the same UID on both sides without a common history (ADR 0024, "An Event created on both sides is the same Event", "A change chosen over a deletion keeps its UID").

- **A UID created on both sides is the same Event:** Base and all its parts are absent, so the one merge gives a **Two-Way Comparison** (ADR 0024, "The Two-Way Comparison"): every part where the sides differ is a row to choose, differing Repeat Rules a Repeat Rule Clash. In an Incoming Sync it is a Conflict where they differ, nothing where they agree. No "keep both".
- **A change chosen over a deletion keeps its UID:** the Event comes back as the same Event, as an Undo of a deletion brings it back, an Exception as an Exception in its UID where its Recurring Event is current. `created_again` (`core/src/event/scope.rs:614`) and its new UID go, with 302's exception for a Recurring Event in it. A server that refuses the UID gives a Sync Error (ADR 0019).
- The merge is automatic, always (ADR 0024); switching it off is ticket 328, which may assume nothing here beyond the comparison's rows.

Spec: US-73, US-156, US-157; "Sync engine". ADRs 0019, 0020 ("An Undo"), 0024. Layout: "The comparison: `compare_event`".

**Blocked by:** 308

**Status:** ready-for-agent

**Effort:** S

**Version:** 0.3

- [ ] A UID created on both sides, equal: agreed, nothing asked; differing in one Field Group: one row, no Base; with differing Repeat Rules: a Repeat Rule Clash (tests through the core interface)
- [ ] A change chosen over a deletion, a single Event and an Exception, keeps its UID and recurrence ID; `created_again` gone
- [ ] 302's tests of "deleted meanwhile" with "save mine" rewritten to the kept UID

## Comments
