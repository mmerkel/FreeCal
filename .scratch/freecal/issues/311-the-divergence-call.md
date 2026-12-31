# 311: The Divergence call

**What to build:** From the Undo and Divergence decisions (2026-12-24 and 2026-12-25, `.scratch/freecal/later/undo-and-conflicts-decisions.md`), after 309 and 310. Every User-Triggered Divergence is answered through the core interface in two steps (ADR 0024, "One dialog for every Divergence", "The core", as amended 2026-12-25), which the Field Group Comparison and the Event Comparison List (window ticket 316) are built on.

- **The call that meets a Divergence answers with it:** an action (an Undo, a redo, a Save over a changed Event, a delete) that clashes anywhere writes nothing and answers the Divergences; Revert Change always answers them (314); the import's compare comes with 318, the Conflicts' with 199. The Divergences are computed in the action's Database Transaction and carry the action and that transaction's Snapshot, for the second call. They hold one per Calendar and UID (ADR 0024, "One Divergence per Calendar and UID"), each with its rows (the parts where Ours and Theirs differ, and one for a whole Event deleted on one side), the Base, Ours and Theirs of each row for the diff, each row's preset (the side the merge takes; a clashing row Theirs, marked), and the UIDs that belong to one move or split (preset all to Theirs where one is, for a Clash). A Repeat Rule Clash's row carries its parts (the rule, the start and time zone, that side's changed Occurrences); the Unimplemented Fields are rows of their Field Groups, those of none one row (ADR 0017). The window words the rows.
- **The second call writes the choices:** a side per row, each row named by a typed key (Calendar, UID, the series or an Occurrence's key, a Field Group or the whole part), with the Snapshot read. The core computes the rows again from that Snapshot, so a key the dialog didn't show is refused. All the action's Events go into one Snapshot. Where something changed since the Snapshot read, the Save is a Stale Edit: Base what the dialog showed, Ours the choice, Theirs now; merged, or the Divergences again on a Clash.
- **Without a Clash** the action writes the merge at once and answers what combined, for the toast. A UID with a Clash merges nothing, and then none of the action is written until the second call.
- **A Stale Edit through it** (`edit_event`, `reschedule_event`, the move, a delete): 302's three outcomes become merged, or answered with the Divergences. A stale delete against any change is a whole-Event Clash. A read Snapshot older than the History Horizon (185; ADR 0023, "Keeping and dropping") is a Two-Way Comparison in place of `Meanwhile::Unknown`; one newer than the newest made is still refused, as no read can have named it (the window hands the reference back, so the core checks it), and writes a Log line naming the Snapshot handed in and the newest: only a bug gets there, and the window's "may have changed meanwhile" doesn't name it (ADR 0021; the user, 2026-12-25).
- **Replaces** `OnConflict` (`core/src/comparison/mod.rs:197`), `StaleChoice` and its "save mine" (`core/src/event/scope.rs:427`), and `UndoAnswer` (`core/src/history/undo.rs:115`); `ChangedSinceRead` keeps `Meanwhile` only where a refusal stays; `Meanwhile::Deleted` goes, as a change to an Event deleted meanwhile is a whole-Event Clash and a delete of one goes ahead (306). Comments citing ADR 0020's gone sections in `core/src/error.rs` point to ADR 0024.
- The merge is automatic, always (ADR 0024); switching it off is ticket 328, which may assume nothing here beyond the comparison's rows.

Spec: US-156, US-157; "Core application interface" (Divergences). ADRs 0019 ("Stale Edit"), 0020 ("An Undo or redo merges where nothing clashes, and asks where something does"), 0024. Layout: "Interfaces designed twice".

**Blocked by:** 310

**Status:** ready-for-agent

**Effort:** M

**Version:** 0.3

- [ ] A Stale Edit over several UIDs, one clashing, writes nothing and answers one Divergence per Calendar and UID with rows, presets, Clash marks and the UIDs of one move, and writes nothing (tests through the core interface)
- [ ] The second call writes the chosen sides in one Snapshot; a key not among the rows is refused; with every row on Theirs it writes nothing on the clashing rows
- [ ] A Save after a change since the Snapshot read is merged, or answers the Divergences again on a Clash, computed in its own Database Transaction
- [ ] A stale edit, move and delete: merged without a Clash, answered with the Divergences with one; a read Snapshot older than the History Horizon gives a Two-Way Comparison; one newer than the newest made is refused with a Log line naming both Snapshots
- [ ] `OnConflict`, `StaleChoice` and `UndoAnswer` gone; the types regenerated, the fake core answering each outcome; the window passes the presets until 316 asks
- [ ] Comments in `error.rs` point to ADR 0024

## Comments
