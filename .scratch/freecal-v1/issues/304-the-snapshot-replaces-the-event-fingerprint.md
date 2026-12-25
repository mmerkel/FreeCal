# 304: The Snapshot replaces the Event Fingerprint

**What to build:** From the grilling after ticket 302 (with the user, 2026-12-22), after 303. The Event Fingerprint (296) goes: a change that writes Event Entries its Occurrence Reference doesn't cover, a change in a wider scope, is checked against the Scope Prompt's Snapshot. Nothing changes in what is combined or refused. Shrunk on 2026-12-25 (the Undo and Divergence decisions, `.scratch/freecal-v1/undo-and-conflicts-decisions.md`): no Recurring Event is opened whole any more (315, next), so `edit_event` and `reschedule_event` will never write Event Entries their reference doesn't cover, and their `fingerprint` parameter, with `OccurrenceDetails`' fingerprint, simply goes here. Until 315 a stale edit of a Recurring Event opened whole isn't caught: the app may lack that between the two tickets (`redesign-plan.md`, decision 1).

- **No fingerprint for an Event alone:** `edit_event`, `reschedule_event` and `OccurrenceDetails` lose it, with nothing in its place (303's reference covers what they write). The tests of a Recurring Event opened whole and its fingerprint (`core/tests/stale_reads.rs`, `a_recurring_event_opened_whole_*`, `only_the_details_of_an_event_opened_whole_carry_a_fingerprint`, and the like in `stale_edits.rs`) are switched off `until ticket 315`, which deletes them with the feature.
- **The wider scopes:** `ExceptionCounts` carries the Scope Prompt's Snapshot in place of its fingerprint, and `WiderChoice` hands it back; stale where the whole UID differs between it and now.
- **The refusal names what changed:** the Field Groups the later change touched over the whole UID (`touched_groups`, `core/src/comparison/mod.rs`), not the empty list 302 gave a fingerprint refusal.
- **Gone:** `EventFingerprint`, `CurrentVersions::fingerprint`, `Loaded::check_fingerprint`, and "Event Fingerprint" in `GLOSSARY.md` and the layout plan.
- **The window, mechanically:** the `fingerprint` argument and fields go from `src/core/CoreApi.ts`, `tauriCore.ts`, the fake core, `src/lib/windowDialogs.svelte.ts`, the editor and their tests; the Scope Prompt hands back the `WiderChoice` it got, as today.

Spec: US-156; "Core application interface". ADRs 0019 (as amended by 303), 0020 ("No Recurring Event is opened whole"). Layout: "By phase", 304.

**Blocked by:** 303

**Status:** ready-for-agent

**Effort:** S

- [ ] A change in "this and following" or "all events" is refused where any Event Entry of its UID changed since its Snapshot, naming the groups touched, and goes ahead where an Undo brought back what was read (tests through the core interface)
- [ ] The tests of a Recurring Event opened whole switched off until 315
- [ ] The Event Fingerprint is gone from the core, the window, `GLOSSARY.md` and the layout plan
- [ ] The types regenerated, the window and the fake core without the fingerprint (window tests)

## Comments

2026-12-25: shrunk to the Scope Prompt's Snapshot (the Undo and Divergence decisions, `.scratch/freecal-v1/undo-and-conflicts-decisions.md`): a Recurring Event opened whole goes with 315, the next ticket, its tests switched off here until then; Effort M to S.
