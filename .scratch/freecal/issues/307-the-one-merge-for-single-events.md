# 307: The one merge, for single Events

**What to build:** From the Undo and Divergence decisions (with the user, 2026-12-23 to 2026-12-25, `.scratch/freecal/later/undo-and-conflicts-decisions.md`). Every Divergence is merged by one rule over three values of one kind, Base `b`, Ours `o`, Theirs `t`, absent being a value too (ADR 0024, "One merge at four levels"): `o == t` agreed, `o == b` take `t`, `t == b` take `o`, else descend into the parts where the level allows it, otherwise a Clash. This ticket builds the rule and levels 1 (the UID: the Event with its Exceptions) and 4 (the Field Group) for single Events; 308 adds levels 2 and 3 for Recurring Events.

- **The code:** one `merge` over a value type and one `parts` per level, in `core/src/comparison/mod.rs`. Level 1 descends where `o` and `t` are both present, else a whole-Event Clash (deleted against changed); level 4 never descends, a Clash of the row. A single Event has no rule and no Exceptions; its start, its time zone and all-day are its Occurrence part, compared as one row (so both moving it differently is a Clash of that row), and becoming or stopping repeating is a change of the Occurrence part.
- **Duration, not end** (ADR 0024, "Duration, not end"): the comparison sees a duration Field Group (the length, the end's time zone, all-day) in place of the end; the stored start and end stay, and the CalDAV writer still writes `DTEND`. The length is the difference of the instants for a timed Event, of the wall times for a floating one, in days for an all-day one; the merged end is the merged start plus the merged length, in the merged end zone. A move against a change of length combines (9–10 moved to 10–11 against 9–11 gives 10–12); all-day toggled against a change of length is a Clash of the duration row.
- **Only the same Field Group clashes** (ADR 0024, "Only the same Field Group clashes"): `clashing_groups` (`core/src/comparison/mod.rs:300`) and the rule that the times clash with every shown group go, from the Undo, the Stale Edit and the Server Event Merge alike. `FieldGroup` (`comparison/mod.rs:470`) gets the duration group; the times leave it for the Occurrence part. 302's `Meanwhile::Changed { groups }` names the clashing rows by the new rule.
- **Replaces** X1, X2, X5 and X9 of `compare_event` (`comparison/mod.rs:240`) for single Events: the outcomes O1 to O5 leave the code, as they name equality patterns. The callers (the Undo, the Stale Edit, the Incoming Sync's comparison) get the merge's result and its Clashes; `OnConflict` stays until 311.
- **Comments:** repoint those citing ADR 0020's gone sections ("Where both changed", "Asking first", `comparison/mod.rs`) to ADR 0024.
- The merge is automatic, always (ADR 0024); switching it off is ticket 328, which may assume nothing here beyond the comparison's rows.

Spec: US-73, US-156, US-157; "Sync engine", "Calendar History". ADRs 0019 ("Server Event Merge"), 0020 ("An Undo or redo merges where nothing clashes, and asks where something does"), 0024. Layout: "The comparison: `compare_event`".

**Blocked by:** 315

**Status:** ready-for-agent

**Effort:** M

**Version:** 0.3

- [ ] One `merge` over a value type with `parts` for levels 1 and 4; `compare_event`'s X1, X2, X5 and X9 replaced for single Events, O1 to O5 gone from the code
- [ ] Property tests: `merge(b, o, o) = o`, `merge(b, b, t) = t`, `merge(b, o, b) = o`; swapping Ours and Theirs swaps the outcome and keeps the same Clashes
- [ ] A test table with one case per pair of change kinds (none, created, deleted, a Field Group changed, the Occurrence part changed), at the UID and the Field Group
- [ ] The duration Field Group, with a property test that the conversion back gives the stored end exactly (timed, floating, all-day, an end in another time zone); a move against a change of length combines; all-day against a change of length clashes
- [ ] The times clash only with themselves: `clashing_groups` gone; a move against a new Location combines in an Undo, a Stale Edit and a Server Event Merge (tests through the core interface)
- [ ] `FieldGroup` with the duration group; the types regenerated (`FREECAL_WRITE_TYPES=1 cargo test -p freecal-core`) and the fake core's samples
- [ ] Comments in `comparison/mod.rs` point to ADR 0024, none to ADR 0020's gone sections

## Comments
