# 304: The Snapshot replaces the Event Fingerprint

**What to build:** From the grilling after ticket 302 (with the user, 2026-12-22), after 303. The Event Fingerprint (296) goes: a change that writes Event Entries its Occurrence Reference doesn't cover is checked against a Snapshot too. Nothing changes in what is combined or refused.

- **A Recurring Event opened whole:** `edit_event` and `reschedule_event` lose their `fingerprint` parameter, and `OccurrenceDetails` its fingerprint; the editor's Snapshot (its reference's) is the read, and the change is stale where the Entry Versions of the whole Calendar and UID differ between it and now.
- **The wider scopes:** `ExceptionCounts` carries the Scope Prompt's Snapshot in place of its fingerprint, and `WiderChoice` hands it back; stale where the whole UID differs between it and now.
- **The refusal names what changed:** the Field Groups the later change touched over the whole UID (`touched_groups`, `core/src/comparison/mod.rs`), not the empty list 302 gave a fingerprint refusal.
- **Gone:** `EventFingerprint`, `CurrentVersions::fingerprint`, `Loaded::check_fingerprint`, and "Event Fingerprint" in `GLOSSARY.md` and the layout plan.
- **The window, mechanically:** the `fingerprint` argument and fields go from `src/core/CoreApi.ts`, `tauriCore.ts`, the fake core, `src/lib/windowDialogs.svelte.ts`, the editor and their tests; the Scope Prompt hands back the `WiderChoice` it got, as today.

Spec: US-156; "Core application interface". ADRs 0019 (as amended by 303). Layout: "By phase", 304.

**Blocked by:** 303

**Status:** ready-for-agent

**Effort:** M

- [ ] A Recurring Event opened whole, and a change in "this and following" or "all events", is refused where any Event Entry of its UID changed since its Snapshot, naming the groups touched, and goes ahead where an Undo brought back what was read (tests through the core interface)
- [ ] The Event Fingerprint is gone from the core, the window, `GLOSSARY.md` and the layout plan
- [ ] The types regenerated, the window and the fake core without the fingerprint (window tests)

## Comments
