# 319: An Event's History names the comparison's Field Groups

**What to build:** Since 302, `FieldGroup` (`core/src/comparison/mod.rs`) is part of the core interface: a refused Stale Edit (`Meanwhile::Changed { groups }`, `core/src/error.rs`) and a combined one (`SavedEdit::combined_with`, `core/src/event/scope.rs`) name Field Groups by it. An Event's History names the same groups by a second enum, `ShownGroup` (`core/src/history/event_history.rs:90`: `Times, Title, Location, Description`), in its `Unshown { of }` lines. The window gets two types for one concept, and ticket 307 changes `FieldGroup`'s members (the duration group; the start, its time zone and all-day join the Occurrence part), so the two drift apart. Decide, after 307, whether An Event's History names its lines by `FieldGroup` (or the merge's rows), with `ShownGroup` gone, or whether it keeps a group of its own because it shows the times as one line.

Spec: "Calendar History"; "Core application interface". ADRs 0020, 0024. Layout: "Not scheduled", 319.

**Blocked by:** 307

**Status:** needs-triage

**Effort:** S

- [ ] Decided with the user: An Event's History names its lines by the comparison's Field Groups, or keeps `ShownGroup` with the reason recorded here
- [ ] If decided so: `ShownGroup` gone, An Event's History naming `FieldGroup` (tests through the core interface); the types regenerated and the fake core's samples

## Comments

From the review of 302. Strongest con: An Event's History shows the times as one line, which 307 splits into the Occurrence part and the duration; naming its lines by `FieldGroup` would split that line in two or need a mapping, which may cost more than a second enum.
