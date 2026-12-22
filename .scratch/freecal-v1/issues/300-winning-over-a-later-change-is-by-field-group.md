# 300: Winning over a later change is by Field Group

**What to build:** From the grilling of 298 (with the user, 2026-12-22, Q36 c). Where one side wins over a later change, it wins by the Field Groups, no longer whole: in every Occurrence changed on both sides, each Field Group the winning side changed is its, and the other side's changes to other groups stay (ADR 0020, "Asking first", amended). Today the comparison's one way of winning takes that side's version of the Occurrence whole (`OnConflict::Win`, `core/src/comparison/mod.rs:181`), for "Undo all over the later changes" and its redo. This ticket changes that rule for Undo, so that 302's "Save mine anyway" on a Stale Edit uses the same one; one rule for "my side wins", in one place.

- **The comparison:** `OnConflict::Win(side)` combines each clashing Occurrence by the Field Groups, the winning side's where it changed a group, the other's where only it did. A clash between a whole Recurring Event and one Occurrence (ADR 0020, "Where both changed") is decided per Occurrence by the same rule. Where the winning side deleted the Occurrence, or the other did, the winner's side stands whole, as there are no groups to combine.
- **The times clash with every group** (ADR 0020): after winning, the winner's times and the other side's changed location can stand together. That is the combination the comparison doesn't make by itself; here the user chose it, after the dialog named the later change.
- **Undo:** "Undo all over the later changes" and "Redo all over the later changes" go through it unchanged in their callers (`core/src/history/undo.rs:797`). The Undo dialog's texts don't change.
- **No other caller:** the Server Event Merge (198) never wins; it reports a Conflict.

Spec: "Undo" (no change of wording). ADR 0020 ("Asking first", "Where both changed"), ADR 0019 ("A Stale Edit is no Conflict"). Layout: "By phase", 300.

**Blocked by:** none

**Status:** done

**Effort:** S

- [x] Winning combines each clashing Occurrence by the Field Groups, the winner's where it changed a group and the other side's elsewhere (unit tests in `comparison/`)
- [x] A whole Recurring Event against one Occurrence, and a deleted side, are decided as above (unit tests)
- [x] "Undo all over the later changes" and its redo keep a later change to another Field Group (tests through the core interface)
- [x] The questions above decided and recorded here

## Comments

Started from commit 788848b.

Decision (approved by the user, 2026-12-22): where the Occurrences a winning side decides one by one don't fit together in one Event (two Exceptions on one day of an all-day series: `an_undo_that_would_put_two_exceptions_on_one_day_is_a_conflict`, `core/tests/recurrence_scopes.rs`), the Undo's existing fallback (`as_before`, `core/src/history/undo.rs`) takes the state before whole, as it did. Strongest con: there the later changes to other groups are lost after all, without the dialog having said so; the alternative, refusing or asking again, needs a new answer in the dialog, which the ticket rules out ("The Undo dialog's texts don't change"). Likewise an Occurrence whose versions are of different Event Entries (a move, an Exception made again) is still won whole (`of_one_event_entry`).

Decision (approved by the user, 2026-12-22): a winning side that changed every group the other side changed is reported as `Ours`/`Theirs`, not as a `Combined` equal to it, so that the Undo still brings back the stored row (`ContentAfterwards::BroughtBack`) instead of writing new content. Strongest con: two outcomes for "the winner's version", told apart by whether anything of the other side survives.

Observation: with the Recurring Event against one Occurrence decided per Occurrence, "Undo all over the later changes" of an Exception's rename after the series was made all-day brings back that Exception (timed) and keeps the series all-day, instead of the whole timed series as before (`an_undo_of_a_change_to_an_exception_asks_where_a_change_to_all_day_ended_it`, rewritten). That follows the ticket's rule; an Exception left naming no Occurrence is 297's question.

The rule "my side wins by Field Group" applies at: `compare_event` with `OnConflict::Win` (`core/src/comparison/mod.rs`, `won`), the only place it is decided; `compared` in `core/src/history/undo.rs`, which calls it for "Undo/Redo all over the later changes" and falls back to the state before whole where the outcome spans Event Entries or doesn't fit in one form (above); the Incoming Sync and `changed_between` call it with `Report` only, and never win. 302's "Save mine anyway" is to call the same `Win`.

Layout plan: the comparison's section ("B, per UID", `OccurrenceOutcome`) carries the "(changed in ticket 300: …)" note.

New terms: none for the glossary; code only (approved by the user, 2026-12-22): `won`, the outcome of one Occurrence a side wins; `by_group`, one content from two sides by Field Group with the first's groups first (`core/src/comparison/mod.rs`).

Conformance Breaches: none.
