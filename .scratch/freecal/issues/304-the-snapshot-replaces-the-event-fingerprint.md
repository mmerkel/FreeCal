# 304: The Snapshot replaces the Event Fingerprint

**What to build:** From the grilling after ticket 302 (with the user, 2026-12-22), after 303. The Event Fingerprint (296) goes: a change that writes Event Entries its Occurrence Reference doesn't cover, a change in a wider scope, is checked against the Scope Prompt's Snapshot. Nothing changes in what is combined or refused. Shrunk on 2026-12-25 (the Undo and Divergence decisions, `.scratch/freecal/later/undo-and-conflicts-decisions.md`): no Recurring Event is opened whole any more (315, next), so `edit_event` and `reschedule_event` will never write Event Entries their reference doesn't cover, and their `fingerprint` parameter, with `OccurrenceDetails`' fingerprint, simply goes here. Until 315 a stale edit of a Recurring Event opened whole isn't caught: the app may lack that between the two tickets (`redesign-plan.md`, decision 1).

- **No fingerprint for an Event alone:** `edit_event`, `reschedule_event` and `OccurrenceDetails` lose it, with nothing in its place (303's reference covers what they write). The tests of a Recurring Event opened whole and its fingerprint (`core/tests/stale_reads.rs`, `a_recurring_event_opened_whole_*`, `only_the_details_of_an_event_opened_whole_carry_a_fingerprint`, and the like in `stale_edits.rs`) are switched off `until ticket 315`, which deletes them with the feature.
- **The wider scopes:** `ExceptionCounts` carries the Scope Prompt's Snapshot in place of its fingerprint, and `WiderChoice` hands it back; stale where the whole UID differs between it and now.
- **The refusal names what changed:** the Field Groups the later change touched over the whole UID (`touched_groups`, `core/src/comparison/mod.rs`), not the empty list 302 gave a fingerprint refusal.
- **Gone:** `EventFingerprint`, `CurrentVersions::fingerprint`, `Loaded::check_fingerprint`, and "Event Fingerprint" in `GLOSSARY.md` and the layout plan.
- **The window, mechanically:** the `fingerprint` argument and fields go from `src/core/CoreApi.ts`, `tauriCore.ts`, the fake core, `src/lib/windowDialogs.svelte.ts`, the editor and their tests; the Scope Prompt hands back the `WiderChoice` it got, as today.

Spec: US-156; "Core application interface". ADRs 0019 (as amended by 303), 0020 ("No Recurring Event is opened whole"). Layout: "By phase", 304.

**Blocked by:** 303

**Status:** done

**Effort:** S

- [x] A change in "this and following" or "all events" is refused where any Event Entry of its UID changed since its Snapshot, naming the groups touched, and goes ahead where an Undo brought back what was read (tests through the core interface)
- [x] The tests of a Recurring Event opened whole switched off until 315
- [x] The Event Fingerprint is gone from the core, the window, `GLOSSARY.md` and the layout plan
- [x] The types regenerated, the window and the fake core without the fingerprint (window tests)

## Comments

2026-12-25: shrunk to the Scope Prompt's Snapshot (the Undo and Divergence decisions, `.scratch/freecal/later/undo-and-conflicts-decisions.md`): a Recurring Event opened whole goes with 315, the next ticket, its tests switched off here until then; Effort M to S.

2026-12-26 (implementation): Started from commit f2c311a.

Decisions, for review:
- **The counts' Snapshot is their own read's** (approved, 2026-12-26), not the reference's: `Core::exception_counts` and `Core::reschedule_exception_counts` read in one Database Transaction they drop, as `occurrence_details` does, and the counts carry its Snapshot (`Store::read_snapshot`), so a change to another Exception between the read and the Scope Prompt doesn't refuse the change the user chose by counts that already saw it. Strongest con: one more Database Transaction per Scope Prompt, and the counts' Snapshot can be newer than the reference's, so the window holds two Snapshots for one change.
- **The refusal's groups are compared over the whole UID by recurrence ID** (`Loaded::touched_since`, `core/src/event/mod.rs`), `touched_groups` of its Entry Versions at the Snapshot against now, as the Divergence compares a UID. Strongest con: it leans on the Local Store's one current Exception per recurrence ID (`entry_version_span_one_current_exception`), and `uid_versions` panics where that is ever loosened. (Built first per Event Entry, on the wrong belief that two Exceptions may share a recurrence ID; the user chose this, 2026-12-26.)
- **`only_the_details_of_an_event_opened_whole_carry_a_fingerprint` deleted** (approved, 2026-12-26, with a note to rename the switched-off `…_fingerprint_…` test if 315 switches it on), not switched off until 315 as the ticket says: it reads `OccurrenceDetails::fingerprint`, which goes here, so it can't compile. `a_recurring_event_opened_whole_is_refused_…` (without its "none handed" case, as no fingerprint is handed) and `a_recurring_event_opened_whole_goes_ahead_…` are switched off `until ticket 315`; `an_exception_opened_whole_needs_no_fingerprint` stays on, renamed `an_exception_opened_whole_goes_ahead_when_another_exception_changed`. Strongest con: 315 has one test fewer to delete, and the name of the switched-off `…_goes_ahead_with_the_fingerprint_of_its_details` still says "fingerprint", kept as switching off keeps a name.

Built: `WiderChoice::snapshot` and `ExceptionCounts::snapshot` (`event/scope.rs`) in place of the fingerprint; `ScopeChoice::checked` refuses through `Loaded::check_as_read` (the UID at that Snapshot by `Source::events_with_uid_at`, compared by `CurrentVersions::are`), `Meanwhile::Unknown` at a Snapshot the Local Store can't tell; `edit_event`, `reschedule_event` and `OccurrenceDetails` lose the fingerprint, and until 315 a Recurring Event opened whole is refused only where its reference is stale. New tests in `core/tests/stale_reads.rs`: the counts carry their read's Snapshot; refused naming the groups (an Exception made since: the times; renamed: the title; deleted since: the times); going ahead after an Undo and after a change to another Event; unknown Snapshots. The window, the fake core's samples and their tests hand back the counts' `snapshot`.

New terms: none (code names only: `Loaded::check_as_read`, `Loaded::touched_since`, `CurrentVersions::are`, the test helper `read_now`).

Conformance Breaches: none.


2026-12-26: Review of f2c311a..edb5b94.
- Fixed: no test refused a change in a wider scope where the Recurring Event itself changed since the counts; `a_wider_scope_change_is_refused_when_the_recurring_event_changed_since_the_counts` (`core/tests/stale_reads.rs`), naming the title.
- Fixed: the doc of `Meanwhile::Changed` (`core/src/error.rs`) still said a refusal without a comparison names none where only other Event Entries changed; it now names the groups touched over the whole UID for a change in a wider scope.
- Fixed: the doc of `CoreError::ChangedSinceRead` now says a change in a wider scope whose counts' Snapshot the Local Store can't tell is refused too (as `Meanwhile::Unknown`).
- Fixed: `CurrentVersions::are` (`core/src/store/mod.rs`) claimed "exactly"; it now names what holds it, a read at one Snapshot naming each Event Entry once.
- Fixed: the comment in `an_exception_made_at_the_occurrence_refuses_each_change` read as if 315 would refuse a Recurring Event opened whole over its Exceptions; 315 deletes those tests.
- Fixed: the read in one Database Transaction that is dropped, copied four times in `core/src/lib.rs` (the grid's read, the details, both counts), is `Core::in_one_read`. Strongest con: one more indirection to read past in `lib.rs`.
- Fixed: `Loaded::touched_since` renamed `Loaded::touched_over_uid` (`core/src/event/mod.rs`), as `Opened::touched_since` compares the Occurrence's two parts; the layout plan follows. Strongest con: a name in this ticket's comment above and in 302's layout entry history changes after the fact.
- Declined: the layout plan's 296 and 302 entries still say "Event Fingerprint": history, with the `(changed in ticket 304 …)` notes, as "Departures" asks. Strongest con: a grep for the term still finds it.
- Declined: until 315, the edit or move of a Recurring Event opened whole doesn't catch an Exception changed since (ADR 0021): the ticket and `redesign-plan.md` decision 1 accept the gap. Strongest con: an Exception changed meanwhile can be overwritten without a word until 315.
- Declined: renaming the test helper `read_now` (it gives the Snapshot a read made now names; its doc says so). Strongest con: at a call site the name doesn't say it is a Snapshot.
- Declined: renaming `CurrentVersions::are`: `self.versions.are(&then)` reads as meant. Strongest con: the name is weak in a search.
- Declined: `GLOSSARY.md` "Stale Edit" says an Event opened whole is its own Event Entry alone, untrue for a Recurring Event opened whole until 315; the entry is "Planned as so worded". Strongest con: the glossary misdescribes the app between the two tickets.

New terms: none (code names only: `Core::in_one_read`, `Loaded::touched_over_uid`).

Conformance Breaches: none.
