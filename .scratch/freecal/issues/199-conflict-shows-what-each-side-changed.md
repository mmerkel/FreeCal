# 199: A Conflict shows what each side changed

**What to build:** Each Conflict the core lists (190) comes with its rows, what the Field Group Comparison shows and 191 resolves (ADR 0019, "What a Conflict shows"; ADR 0024, "One dialog for every Divergence"). Old ticket 135 (`git show design/snapshot-line:.scratch/freecal-v1/issues/135-conflict-shows-what-each-side-changed.md`), rewritten 2026-12-25 for the Undo and Divergence decisions (`.scratch/freecal/later/undo-and-conflicts-decisions.md`): in place of a list of what each side changed, the Conflict is the one comparison as if sync had been off.

- **The comparison** (`history/conflict.rs`): Base the Last Agreed Version kept in the Conflict Event Entries, Ours the User's Version, both from the Incoming Sync Snapshot that opened the Conflict, and Theirs the current state, which is the server's latest version; merged by the one merge (ADR 0024; 307 to 309). Its rows are the parts where that merge gives other than the current state: a Clash, or a part where the user's change isn't in effect. The comparison only shows; it never writes the current state.
- **Computed whenever read, never stored:** so a row can go (the server has taken the user's value) or turn from taking the user's into a Clash (the server changed it later). 191 calls the same function to end a Conflict with no rows left in an Incoming Sync, and to name what of the User's Version wasn't kept when a change of the user's ends one.
- **Answered as Divergences** of 311's type, with the Conflicts listed (the call that meets a Divergence answers with it): one per Conflict, each row by its typed key, with the Base, Ours and Theirs of the row for the diff, its preset (the side the merge takes; a clashing row the server's, marked), and a row for a whole Event deleted on one side. A Recurring Event's rows are those of the merge: per Occurrence where its Occurrences are made the same way, otherwise one Repeat Rule Clash row with its parts (the rule, the start and time zone, that side's changed Occurrences). The Unimplemented Fields are rows of their Field Groups, those of none one row (ADR 0017). The window labels the sides "Server" and "Yours" and words the rows (316, 205).
- **Without a Last Agreed Version** (both sides created the UID, or 195's untrusted base): a Two-Way Comparison, its rows where the User's Version and the current state differ, without saying which side changed what.
- The merge is automatic, always (ADR 0024); switching it off is ticket 328, which may assume nothing here beyond the comparison's rows. So nothing here may assume a Conflict has a Clash.
- **Types:** the list's types carry the Divergences; regenerate the TypeScript types and give the fake core its answer. Every value in a row is a stored field and untrusted.

Spec: US-73, US-76, US-157; "Core application interface" (Divergences); "Untrusted content". ADRs 0019 ("The Conflict tables", "What a Conflict shows"), 0024, 0017 (the Unimplemented Fields' rows). Layout: "The target module tree" (`history/conflict.rs`); "By phase", P4, 199.

**Blocked by:** 190, 311

**Status:** ready-for-agent

**Effort:** S

**Version:** 0.3

- [ ] Each listed Conflict comes with its rows, from the merge of the Last Agreed Version, the User's Version and the current state, computed on reading: the Clashes, and the parts where the user's change isn't in effect
- [ ] A later change on the server that takes the user's value removes that row; one that changes a row the user's change was taking turns it into a Clash
- [ ] A Recurring Event: per-Occurrence rows, and one Repeat Rule Clash row with its parts where the rule differs
- [ ] Without a Last Agreed Version, a Two-Way Comparison; a side without the Event is one row for the whole Event; the Unimplemented Fields are rows of their Field Groups and "Other details"
- [ ] Each row's preset and Clash mark, and its typed key accepted by 311's second call
- [ ] Written test-first through the core interface

## Comments

- 2026-12-25: rewritten for the Undo and Divergence decisions (batch D6 of `.scratch/freecal/later/undo-and-conflicts-decisions.md`): the Conflict's rows are the comparison as if sync had been off, against the current state, recomputed whenever shown, and answered as 311's Divergences with the Conflicts listed. Blocked by 311.
