# 303: A read names its Snapshot

**What to build:** From the grilling after ticket 302 (with the user, 2026-12-22). A read names the Snapshot it was made at (`GLOSSARY.md`, "Snapshot": the grid's Snapshot, the details' Snapshot, the editor's Snapshot, the Scope Prompt's Snapshot). Every Occurrence Reference carries `snapshot: SnapshotId` in place of its Occurrence Version, copied by the core from the read's Database Transaction. Nothing changes in what is combined or refused; this ticket swaps the mechanism, and 304 does the same for the Event Fingerprint.

- **Stale:** a change is stale where the Entry Versions it would write differ between its Snapshot and now. For a change to an Event alone those are the Occurrence's two parts: the Event Entry without a recurrence ID in its Calendar and UID, and the Exception at the Occurrence's recurrence ID. An Undo that brings back what was read makes the read current again (ADR 0020), as today.
- **The base:** a Store reader gives the Entry Versions of a Calendar and UID at a Snapshot, from `entry_version_span` (begun at or before it, not ended by it; an empty `begin` begun before the oldest Snapshot kept). It replaces `Source::versions_read` and `VersionsRead` (302) and the Occurrence Version's check (`CurrentVersions`, `core/src/store/mod.rs`) for the parts alone; 302's comparison takes its base from it.
- **A Snapshot the core can't use**, older than the oldest kept (dropped after 90 days, 185) or newer than the newest (the reference is untrusted), is refused as `Meanwhile::Unknown` (new term, code only, approved in the grilling). The case "not of the Event's Calendar and UID" goes away.
- **Every Snapshot writer takes the Snapshot read** (added 2026-12-25, from the Undo and Divergence decisions in `.scratch/freecal-v1/undo-and-conflicts-decisions.md`; ADR 0024, "A Save over a changed Event is a Stale Edit"): the Snapshot Writer is handed the Snapshot its caller read, the Undo's and the redo's included, not only the edits'. Until 311 and 313 an Undo hands the Snapshot of its own Database Transaction; 311 makes a Save over a change since that Snapshot a Stale Edit. `Meanwhile::Unknown` for a Snapshot older than the oldest kept stays until 311 makes it a Two-Way Comparison.
- **The seam:** inside the core each change takes the Occurrence Identity and the Snapshot apart; only the interface layer (`Core`, `core/src/lib.rs`) takes them out of the Occurrence Reference, so handing the Snapshots back beside the reference later stays one ticket of interface work.
- **The grid shows one read:** one `list_occurrences` per visible range, in one Database Transaction, so one Snapshot (stated in the ADR, holds by construction).
- **ADR 0019 amended** ("A Stale Edit is no Conflict" and where the Occurrence Version and the Event Fingerprint are decided): the Snapshot a read was made at replaces both, why, the grid's one read, `Unknown`, the seam. **`GLOSSARY.md`:** Occurrence Version removed, Occurrence Reference and Stale Edit rewritten.
- **The interface:** the TypeScript types regenerated (`FREECAL_WRITE_TYPES=1 cargo test -p freecal-core`); the window treats the reference as opaque, so it changes only where it words `changedSinceRead` by its `meanwhile` (`unknown` is 291's to word) and the fake core's samples.

Spec: US-156; "Core application interface". ADRs 0019, 0020 ("An Undo"), 0023 ("Keeping and dropping"), 0024 ("A Save over a changed Event is a Stale Edit"). Layout: "By phase", 303.

**Blocked by:** 302

**Status:** ready-for-agent

**Effort:** M

- [ ] Every Occurrence Reference a read answers carries the read's Snapshot, taken in its Database Transaction; a write between two reads gives them different ones (tests through the core interface)
- [ ] The stale-read and stale-edit tests pass with unchanged meaning (`core/tests/stale_reads.rs`, `stale_edits.rs`, `event_ids.rs`), an Undo bringing back what was read included
- [ ] A Snapshot newer than the newest, or older than the oldest kept, is refused as `Meanwhile::Unknown` and writes nothing
- [ ] Every Snapshot writer, the Undo's and the redo's included, is handed the Snapshot read (by the type of the Snapshot Writer's entry point)
- [ ] The Occurrence Version is gone from the code, `GLOSSARY.md` and the layout plan; ADR 0019 amended
- [ ] The types regenerated and the fake core's samples

## Comments

2026-12-25: gains that every Snapshot writer, the Undo's too, is handed the Snapshot read (the Undo and Divergence decisions, `.scratch/freecal-v1/undo-and-conflicts-decisions.md`), so 311 can make a Save over a change since it a Stale Edit.
