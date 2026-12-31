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

2026-12-22: Review of 788848b..ab14c3c.

- Fixed, judgement (comments made untrue): the comparison's module documentation (`core/src/comparison/mod.rs`, "Recurring Events") said without condition that a change to the Recurring Event counts for every Occurrence and that a Conflict on any Occurrence is one of the whole UID; it now says this holds where a Conflict is reported. `OnConflict`'s documentation named only an Occurrence changed on both sides, not a Recurring Event against an Exception. `compared` (`core/src/history/undo.rs`) now says that where `theirs` wins, an Occurrence of another Event Entry is taken whole.
- Fixed, hard (layout plan, "Departures"): the comparison's section ("B, per UID", `UidOutcome`) kept the old "with the winner's version whole, the whole UID's for a Conflict of the UID" ahead of the 300 note; edited to the new shape, the old wording kept in the note. "B, per UID"'s "a Conflict covers the whole UID" now says a reported one. 267's note ("winning takes the whole UID back") carries a "(changed in ticket 300: …)".
- Fixed, smell (Mysterious Name): `won`'s closure shadowed `winner` and `other` with the booleans of one group (`by_winner`, `by_other` now). The unit test for a side with no version also covers two different creations, which are no deletion: renamed `a_winning_side_stands_whole_where_a_side_has_no_version` (`core/src/comparison/tests.rs`).
- Declined, invariant: with `Win`, `compare_event` never returns `UidOutcome::Conflict`, and only review holds that. A function of its own for winning that returns the map would change the interface the layout plan chose (B, with `OnConflict`) and that 302's "Save mine anyway" is written against. The `Conflict` arm in `compared` is still reached with `Report`. Strongest con: a caller with `Win` still has to handle a Conflict that can't come.
- Declined, smell (Duplicated Code): each side's changed Field Groups are computed in `won` or `combined` and again in `by_group`. Passing them in would give `by_group` five parameters that travel in pairs. Strongest con: the same forms are compared twice per Occurrence that is won or combined.
- Declined, smell (Repeated Switches): the `match side` that picks winner and other in `won`, beside `Side::outcome`. These are two lines, and a `Side` method only for this one call would add nothing. Strongest con: a third use would repeat it.
- Declined, smell (Primitive Obsession, test): tuple indices in `an_undo_of_a_change_to_an_exception_asks_where_a_change_to_all_day_ended_it` (`core/tests/recurrence_scopes.rs`), where the file's other tests use the same tuples. Strongest con: the reader has to count fields.
- Declined, comment: ADR 0019's "a change to the Recurring Event itself counts as a change to every Occurrence … never combined" is about the Incoming Sync, which never wins; it still holds there. Deciding Occurrence by Occurrence under `Win` is the ticket's rule.
- Noted: two different creations of one Occurrence (no base) are also won whole, by the same reason as a deletion, as there is nothing to compare groups against; documented on `won` and `OnConflict::Win` and tested.
- Decision (approved by the user, 2026-12-22, ADR amended as proposed): ADR 0022 ("A UID is replaced as a whole …") says "A change of a Recurring Event against one of its Exceptions is a Conflict of the whole UID (ADR 0019, ADR 0020), so no comparison mixes two states". Since 300, "… all over the later changes" decides such a UID Occurrence by Occurrence and mixes the two states. `compared` keeps each recurrence ID in the form one side stores, puts the outcome in one form (`in_one_form`), and takes the state before whole where it doesn't fit (`as_before`). Proposed amendment: "… is a Conflict of the whole UID where it is reported (ADR 0019, ADR 0020); an Undo winning over it decides Occurrence by Occurrence, keeps each recurrence ID as one side stores it and puts the outcome into one form, else takes the state before whole." Strongest con of amending: the ADR's reason for not converting recurrence IDs ("no comparison mixes two states") then rests on the Undo's fallback, not on the comparison alone.
- Follow-ups: none.
- New terms: none.
- Conformance Breaches: none.
