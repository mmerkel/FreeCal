# 294: Edits and moves made on a stale read are refused

**What to build:** From the grilling of ticket 291 (with the user, 2026-12-21, Q1, Q2, Q7). Every Occurrence and its details carry an Occurrence Reference, and an edit or move hands it back; the core refuses one whose Occurrence Version is no longer current, in the write's Database Transaction, writing nothing. Today such a change goes ahead on what the user no longer sees. The window shows the refusal from 291; until then it shows the error as any other.

- **The Occurrence Version:** the Entry Version IDs (`EntryVersionId`, `core/src/store/mod.rs`) an Occurrence was read at: the current one of the Event Entry without a recurrence ID in its Calendar and UID (single Event or Recurring Event), and the current one of the Exception at the Occurrence's recurrence ID, each or none. The recurrence ID is the identity's, or for an Exception its Entry Version's. A change that only touched Unimplemented Fields makes it stale too (Q2, no second rule).
- **The Occurrence Reference:** `{ identity, version, kind }` on `Occurrence` and `OccurrenceDetails`, from the same read as the rest. `kind` is the Event Kind (`EventKind`, `core/src/event/mod.rs`) the core computes; it moves into the reference from `Occurrence.kind` and the details' `kind`, and the core ignores it on input. The version is plain on the wire and opaque in TypeScript (a branded type, `src/test/ids.ts` makes one); its Rust fields are built and read only by the Local Store and History, with the Clippy exception (`core/clippy.toml`, `disallowed-types`) confined to them.
- **The operations:** `edit_event`, `reschedule_event`, `edit_occurrence` and `reschedule_occurrence` (`core/src/lib.rs`) take the reference in place of the ID or identity. Order of checks: an identity naming nothing current is `EventNotFound` as today; else a stale version is `CoreError::ChangedSinceRead` (code only), "This event changed in the meantime. Look at it again and repeat your change." (ADR 0021; the text is expected to change with the Conflict work, 298).
- **The window:** passes the reference it read through; `gridDrag.ts` carries it in the extendedProps in place of the name and kind. No new reaction yet (291).
- **Transient breakage:** allowed where it saves work; the deletes and counts follow in 295.

Spec: "Creating and editing Events", "Sync". ADR 0020, ADR 0021, ADR 0023. Layout: "By phase", 294.

**Blocked by:** 293

**Status:** ready-for-agent

**Effort:** M

- [ ] `Occurrence` and `OccurrenceDetails` carry an `OccurrenceReference` with its `OccurrenceVersion` and Event Kind; `Occurrence.kind` is gone
- [ ] Each of the four operations is refused with `ChangedSinceRead`, writing nothing, after a change since the read: to the Event Entry it names, to the Recurring Event of an Occurrence, an Exception created or removed at the Occurrence, and a change to Unimplemented Fields only (a core test per operation and case)
- [ ] A reference read after an Undo that brought back the version read before is current again (a core test)
- [ ] An identity naming nothing current is still `EventNotFound`, not `ChangedSinceRead`
- [ ] The window hands back the reference it read; its mocks and `src/test/ids.ts` make references
- [ ] `GLOSSARY.md` follows: Occurrence Version and Occurrence Reference as written for this ticket, checked against what was built
