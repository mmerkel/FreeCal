# 323: The window holds only Occurrence References

**What to build:** From the review of 321, with the user on 2026-12-26 (ADR 0025). The window names Occurrences by bare Occurrence Identities in several places, and compares them as text across Snapshots without saying so:

- the Selection Key and whether an Occurrence is marked selected (`marks`, `src/lib/windowModel.svelte.ts`), compared with the grid's Occurrences of a later read;
- opening and refreshing the details (`openDetails`, `src/lib/windowDialogs.svelte.ts`; `occurrenceDetails`, `src/core/CoreApi.ts`);
- a refused drag (`refuseDrag`) and the grid's callbacks (`identityOf`, `src/lib/gridDrag.ts`; `CalendarGrid.svelte`);
- the text form and comparison (`identityText`, `sameIdentity`, `src/lib/occurrenceIdentity.ts`);
- the Event whose History and Server Object are read, taken as `identity.event`.

After this ticket the window holds only Occurrence References, opaque in TypeScript (a branded type the window can hold, compare whole and hand back, reading only its Occurrence Kind). It compares two only from one answer of the core. A read of the grid (`Core::occurrences`, `core/src/lib.rs`, its shell command and `CoreApi`) takes the references the window holds, the Selection Key and the open details, and gives them back followed to the read's Snapshot (322's one function), or says they are gone; the window marks and keeps its selection by those. The details' answer carries the Event Entry's ID on its own, which `event_history` and `original_server_data` take. Where a held reference is gone, the selection clears and the details close without a message, as on deletion.

Spec: "Creating and editing Events", "Calendar grid". ADRs 0020, 0025. Layout: "By phase", 221 (the Selection Key), 321.

**Blocked by:** 322

**Status:** needs-triage

**Effort:** M

**Version:** 0.2

- [ ] `OccurrenceReference` is opaque in TypeScript: no module of the window reads its identity or Snapshot; a type test or lint holds it, and review no longer needs to
- [ ] The Selection Key, `marks`, the details, a drag and the grid's callbacks carry the Occurrence Reference; `identityText`, `sameIdentity` and `src/lib/occurrenceIdentity.ts` go
- [ ] `Core::occurrences` takes the held references and answers them followed to its Snapshot, or gone; the window compares references only within one answer; `src/test/answers.ts` and the samples follow
- [ ] The details' answer carries the Event Entry's ID; the window reads Event History and the Server Object by it
- [ ] Window tests: the selection kept over a Reconform of the zone and over a single Event that starts repeating; cleared where the Occurrence is gone; no comparison across answers
- [ ] `FREECAL_WRITE_TYPES=1 cargo test -p freecal-core` run; the generated types and samples follow

## Comments

2026-12-26: From the review of 321, with the user (ADR 0025). Approved by the user: **Following an Occurrence** (glossary). Strongest con: the window can no longer tell on its own that two Occurrences are the same; each read of the grid carries the held references and gives them back, and ranges read in different answers can't be compared, so the window marks by the answer a reference came back in.

- 2026-12-31 (session 3 of the 0.1 plan): version 0.2. Not started before the open question in `.scratch/freecal/later/occurrence-following-discussion.md` ("Critique", "Open") is decided: it holds an alternative simpler than ADR 0025, and the outcome may replace this ticket.
