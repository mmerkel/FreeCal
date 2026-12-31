# 313: An Undo or redo is a Divergence

**What to build:** From the Undo and Divergence decisions (2026-12-23 and 2026-12-25, `.scratch/freecal/later/undo-and-conflicts-decisions.md`), after 312. An Undo or a redo is merged like any Divergence: Base the state after the Snapshot taken back, Ours the state before it, Theirs the state now (ADR 0020, "An Undo or redo merges where nothing clashes, and asks where something does", "What can't be written is left out and named").

- **Merged or asked:** a UID without a Clash is merged and the Undo is made at once; where a UID clashes, nothing is written and the Divergences go through 311, every row preset and the clashing ones marked. Save writes every Event in one Snapshot, which takes back the Snapshot whole, so the next Ctrl+Z moves on; Cancel writes nothing and isn't a step. Save with every row on "Now" is an empty Undo (312).
- **Left out, and named:** only what can't be written: an Event in a Read-only Calendar or a removed one, and a move whose other side can't be written (no one-sided restore or delete of a move). Ctrl+Z still passes over a Snapshot of which nothing can be written; a Snapshot partly left out is taken back, and its left-out Events are reached by Revert Change (314).
- **Go:** the Undo limited to one Event (`uid` of `Core::undo_snapshot`, `core/src/lib.rs:1126`), the History's Undo of a whole Snapshot (Revert Change replaces it, 314), and the one-sided Undo of a move.
- **Comments** in `undo.rs` and `lib.rs` citing "Asking first" or "Limited to one Event" point to ADR 0020's new sections.
- The merge is automatic, always (ADR 0024); switching it off is ticket 328, which may assume nothing here beyond the comparison's rows.

Spec: US-146, US-150; "Calendar History". ADRs 0020, 0024. Layout: "By phase", 313.

**Blocked by:** 312

**Status:** ready-for-agent

**Effort:** M

**Version:** 0.3

- [ ] An Undo over a later change to another Field Group combines and is made at once; over the same Field Group it writes nothing and answers the Divergences (tests through the core interface)
- [ ] Over several UIDs, one clashing: nothing written until the second call; then one Snapshot, and the next Ctrl+Z moves on
- [ ] Redo likewise, its Base the state after the Undo
- [ ] An Event in a Read-only or removed Calendar is left out and named; a move whose other side can't be written is left out whole
- [ ] Before building: the move whose other Calendar was removed is discussed with the user (comment of 2026-12-31), and the outcome is in ADR 0020 and tested
- [ ] `undo_snapshot`'s `uid` and the one-sided Undo of a move gone; comments point to ADR 0020's new sections

## Comments

- 2026-12-31 (with the user): 0.1 blocks an Undo whole where a part of the step can't be written, so a move whose other Calendar was removed puts every older step out of reach for good. The user wants this case discussed before the Undo is built in full. Starting point: ADR 0020 passes over such a move, as nothing of it can be written, so older steps stay within reach; its con is that Ctrl+Z then takes back an older change while the move stays. Also to settle: a Local Store in which 0.1 was already blocked by such a move.
- 2026-12-31 (session 3 of the 0.1 plan): takes over from 312, as 0.1's Undo is never empty: an Undo or redo that changes nothing still writes its Snapshot, so its target is marked, with the answer "already as before" (ADR 0020, "An Undo or redo that changes nothing is still made, empty"); the Snapshot Writer and the Store Check get the exception for `undo` and `redo`. A box for it: Ctrl+Z moves on past the target of an empty Undo.
- 2026-12-31: 0.1 deletes the comparison inside Undo and the Undo limited to one Event (329), so what "Go" names is gone and the merge is built anew on 329's `UndoReply`. The deleted code: tag `design/before-0.1`.
