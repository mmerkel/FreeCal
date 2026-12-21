# 292: An Occurrence is named by its Occurrence Identity

**What to build:** From the grilling of ticket 291 (with the user, 2026-12-21). The flat Occurrence Identity replaces the Occurrence Name, so the window and the core name an Occurrence with one value, which also says which Event its details open. A rename with no change for the user; it is the base the Occurrence Reference (294) is built on.

- **The type:** `OccurrenceName` (`core/src/event/mod.rs`, untagged, `{ event }` or `{ recurringEvent, recurrenceId }`) becomes `OccurrenceIdentity`, `{ event: EventEntryId, recurrenceId?: RecurrenceId }`, `deny_unknown_fields`. `event` is the Exception's ID for an Occurrence an Exception changed, the Recurring Event's for any other Occurrence of its rule, and the Event's own for a single Event or a Recurring Event opened whole. A recurrence ID only for an Occurrence no Exception changed: an Exception's can change its form and its ID already identifies it.
- **What goes:** `Occurrence.event` (the identity's `event` is the Event its details open) and the `OccurrenceName::event()` helper; `Core::delete_occurrence`, `edit_occurrence`, `reschedule_occurrence` and the counts (`core/src/lib.rs`) take the identity. `Event.id` stays until 293, which replaces `Event`.
- **The window:** `src/lib/occurrenceName.ts` becomes `occurrenceIdentity.ts` (`identityText`, `sameIdentity`), still the only place turning an identity into text; the grid's ID (`src/lib/gridDrag.ts`) is its text; the window reads `identity.event` where it read `occurrence.event`. The Selection Key (`windowModel.svelte.ts`) keeps its shape until 293, with `name` an identity.
- **Transient breakage:** allowed where it saves work (redesign plan); a test switched off names this ticket's successor that switches it on.

Spec: none (no change for the user). ADR 0022, ADR 0023. Layout: "By phase", 292.

**Blocked by:** 290

**Status:** ready-for-agent

**Effort:** M

- [ ] `OccurrenceIdentity` replaces `OccurrenceName` in the core and the generated types; an Exception's identity has no recurrence ID, an Occurrence of the rule's has one (a core test of each case, a single-kind Exception included)
- [ ] `Occurrence.event` is gone; the window opens details and finds an Occurrence by its identity
- [ ] A recurrence ID that names no Occurrence any more is refused as before (the existing tests pass with the new type)
- [ ] Nothing changes for the user
- [ ] `GLOSSARY.md` follows: no "Occurrence Name" left outside closed tickets (the glossary entry is replaced already)
