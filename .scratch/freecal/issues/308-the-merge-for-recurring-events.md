# 308: The merge for Recurring Events

**What to build:** From the Undo and Divergence decisions (2026-12-23 to 2026-12-25, `.scratch/freecal/later/undo-and-conflicts-decisions.md`), after 307. Levels 2 and 3 of the one merge (ADR 0024, "One merge at four levels", "Recurring Events are compared per Occurrence while their Occurrences are made the same way"), so a Recurring Event is compared per Occurrence. Takes in 217 (`wontfix` since 2026-12-25): an Exception created on both sides is an ordinary comparison at its Occurrence.

- **Level 2, the Occurrence part:** the schedule (the Repeat Rule, the start, its time zone, all-day), the Exceptions and the Excluded Dates. It descends where the rule, start, time zone and all-day agree on every present state; otherwise a **Repeat Rule Clash**, one row chosen whole, and where the rule differs nothing is inherited (Ours' Exceptions keep their values).
- **Level 3, one Occurrence per key k:** the Occurrence at k in a state is its Exception there; else the one its Recurring Event makes, so a change of the series is inherited by every Occurrence without an Exception; absent where the state excludes k or its rule doesn't make k. It descends into the Field Groups where `o_k` and `t_k` are both present, else a Clash of the Occurrence (cancelled against changed).
- **The keys K:** those of the Exceptions and Excluded Dates in Ours or Theirs; every other Occurrence follows the merged Recurring Event and has no row. An Exception or Excluded Date that names no Occurrence already is a key of its own, compared by its recurrence ID. Recurrence IDs in different forms can't meet, as level 2 only descends where the forms agree.
- **The form of the result** (ADR 0024): the Recurring Event from the merged Field Groups; at each k an Exception where the side the outcome came from had one there (either side, where combined), or where it differs from what the merged Recurring Event makes; an Excluded Date where absent and the rule makes k. So nothing reaches the server that neither side made, and no Exception lands where the rule makes none unless it was there already (ADR 0022, "No invalid Exception is made", by construction).
- **Reading each state in:** two versions of one Occurrence stay an error (`UidVersions::new`, `comparison/mod.rs:161`); a rule that doesn't read makes no Occurrence, its keys compared as stored and the rule as text.
- **No extra rules for rare cases** (ADR 0024): a cancelled Occurrence against a series change is a Clash; the same rule change on both sides with any Occurrence change on either is a Repeat Rule Clash unless the Occurrences agree too.
- **Replaces** the rest of `compare_event` for Recurring Events and the Undo's `as_before` (`core/src/history/undo.rs:883`); 217's stand-in base (`Changing::occurrence`) isn't needed, as level 3's Occurrence made by the rule is the stand-in.
- The merge is automatic, always (ADR 0024); switching it off is ticket 328, which may assume nothing here beyond the comparison's rows.

Spec: US-73, US-76, US-157; "Sync engine". ADRs 0019 ("Server Event Merge"), 0020 ("An Undo or redo merges where nothing clashes, and asks where something does"), 0022, 0024. Layout: "The comparison: `compare_event`".

**Blocked by:** 307

**Status:** ready-for-agent

**Effort:** M

**Version:** 0.3

- [ ] Levels 2 and 3 with their keys; a series renamed on one side and one Occurrence moved on the other combine; the series renamed against an Exception given another title, or a cancelled Occurrence, is a Clash of that Occurrence (tests through the core interface)
- [ ] A Repeat Rule Clash where both changed what makes the Occurrences, or one did and the other changed an Exception or Excluded Date; a series' length changed is no Repeat Rule Clash
- [ ] 217's cases: an Exception's new title on one side against the same Occurrence's new Location on the other, neither in the Base, combine; the same Occurrence's new title on both sides, differently, clash
- [ ] The form of the result: an Exception equal to the series that neither side removed stays; no Exception the merged rule doesn't make, unless it was there
- [ ] Property tests: the equality patterns of 307 over Recurring Events; the result, read back at each key, gives the per-Occurrence outcomes; over random states no new invalid Exception appears
- [ ] `as_before` gone; 177's decision 6 in its ticket comment says 308 replaced it

## Comments
