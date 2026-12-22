# 300: Winning over a later change is by Field Group

**What to build:** From the grilling of 298 (with the user, 2026-12-22, Q36 c). Where one side wins over a later change, it wins by the Field Groups, no longer whole: in every Occurrence changed on both sides, each Field Group the winning side changed is its, and the other side's changes to other groups stay (ADR 0020, "Asking first", amended). Today the comparison's one way of winning takes that side's version of the Occurrence whole (`OnConflict::Win`, `core/src/comparison/mod.rs:181`), for "Undo all over the later changes" and its redo. This ticket changes that rule for Undo, so that 302's "Save mine anyway" on a Stale Edit uses the same one; one rule for "my side wins", in one place.

- **The comparison:** `OnConflict::Win(side)` combines each clashing Occurrence by the Field Groups, the winning side's where it changed a group, the other's where only it did. A clash between a whole Recurring Event and one Occurrence (ADR 0020, "Where both changed") is decided per Occurrence by the same rule. Where the winning side deleted the Occurrence, or the other did, the winner's side stands whole, as there are no groups to combine.
- **The times clash with every group** (ADR 0020): after winning, the winner's times and the other side's changed location can stand together. That is the combination the comparison doesn't make by itself; here the user chose it, after the dialog named the later change.
- **Undo:** "Undo all over the later changes" and "Redo all over the later changes" go through it unchanged in their callers (`core/src/history/undo.rs:797`). The Undo dialog's texts don't change.
- **No other caller:** the Server Event Merge (198) never wins; it reports a Conflict.

Spec: "Undo" (no change of wording). ADR 0020 ("Asking first", "Where both changed"), ADR 0019 ("A Stale Edit is no Conflict"). Layout: "By phase", 300.

**Blocked by:** none

**Status:** ready-for-agent

**Effort:** S

- [ ] Winning combines each clashing Occurrence by the Field Groups, the winner's where it changed a group and the other side's elsewhere (unit tests in `comparison/`)
- [ ] A whole Recurring Event against one Occurrence, and a deleted side, are decided as above (unit tests)
- [ ] "Undo all over the later changes" and its redo keep a later change to another Field Group (tests through the core interface)
- [x] The questions above decided and recorded here
