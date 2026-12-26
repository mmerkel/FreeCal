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

**Status:** done

**Effort:** M

- [x] Every Occurrence Reference a read answers carries the read's Snapshot, taken in its Database Transaction; a write between two reads gives them different ones (tests through the core interface)
- [x] The stale-read and stale-edit tests pass with unchanged meaning (`core/tests/stale_reads.rs`, `stale_edits.rs`, `event_ids.rs`), an Undo bringing back what was read included
- [x] A Snapshot newer than the newest, or older than the oldest kept, is refused as `Meanwhile::Unknown` and writes nothing
- [x] Every Snapshot writer, the Undo's and the redo's included, is handed the Snapshot read (by the type of the Snapshot Writer's entry point)
- [x] The Occurrence Version is gone from the code, `GLOSSARY.md` and the layout plan; ADR 0019 amended
- [x] The types regenerated and the fake core's samples

## Comments

2026-12-25: gains that every Snapshot writer, the Undo's too, is handed the Snapshot read (the Undo and Divergence decisions, `.scratch/freecal-v1/undo-and-conflicts-decisions.md`), so 311 can make a Save over a change since it a Stale Edit.

2026-12-25 (implementation): Started from commit d21b727.

2026-12-25 (implementation): built.

- **Decision, for review:** the Snapshot Writer's entry point (`history::write_snapshot`) takes a `SnapshotRead` (new term, code only): `Handed(SnapshotId)` for the changes handed an Occurrence Reference, or `OwnTransaction`, the newest Snapshot in the writer's own Database Transaction, for creation, import, Incoming Sync, and until 311 and 313 Undo and redo. Strongest con: the type forces a choice but not the right one; a later caller that did read first could pick `OwnTransaction` and so never be stale.
- **Decision, for review:** a read's Snapshot is the newest Snapshot's ID when the read runs (`Store::read_snapshot`), 0 before the first. Strongest con: it relies on the newest Snapshot never being dropped (ADR 0023 keeps the last 90 days without gaps); were it dropped, a read at the older newest would miss the Version Spans that ended with it.
- **Decision, for review:** `Meanwhile::Unknown` is checked first for every change handed a Snapshot, before deleted or changed, also where nothing changed since. Strongest con: an untrusted but harmless reference to an unchanged Event is refused rather than saved.
- **Decision, for review:** the reads (`Core::occurrences`, `Core::occurrence_details`) run in a Database Transaction that is dropped, never committed, and `event::occurrences` and `Opened::load_details` take a `DatabaseTransaction`, so the Snapshot can only be copied from the read's own one. Strongest con: a read now holds a read transaction for its length (`Store::begin` is deferred), and the Local Store runs without WAL, so a writer on another connection waits for a long grid read to end; today the one connection is shared, so nothing waits yet.
- **Decision, for review:** two tests that compared a read before and after a write (`core/tests/import_run.rs`, `core/tests/recurrence_scopes.rs`, after an Undo) now compare apart from the Snapshot (`shown`, `support::at_snapshot_of`), since a read after a write names a new one. Strongest con: they no longer show that the reference itself is the same; `stale_reads.rs` shows the old one current again after the Undo.
- New terms (code only): `SnapshotRead`; `OccurrenceParts`, the Occurrence's two parts at a Snapshot, in place of `VersionsRead`.
- Rules from the changed decisions: every reader that hands out an Occurrence Reference takes its Snapshot from its own Database Transaction; every Snapshot writer is handed the Snapshot read by the type of `history::write_snapshot`; the stale check compares the Entry Versions at the Snapshot (`Store::events_with_uid_at`, from `entry_version_span`) with the current ones, for the Occurrence's two parts; a Snapshot the Local Store can't tell the Event at writes nothing.
- Not done here: the window words `unknown` as it words `changed` (291 words it); the Event Fingerprint stays (304).

Conformance Breaches: none.

2026-12-26 (decision review, with the user): decision 1 kept, `OwnTransaction` renamed `NothingReadBefore`, so that a use reads as the caller's claim that it read nothing before; its doc names the callers it is true of (creation, Incoming Sync) and those it is untrue of until their tickets (import until 318, Undo and redo until 311 and 313). The import is to be treated as an edit: ticket 318 extended so every import choice hands back the preview's Snapshot. Decision 1 approved. Decision 2 approved, with no invariant of a Snapshot always kept (it would need a first Snapshot of its own origin and the drop keeping the newest past 90 days, against Conflict Expiry) and no enum (0 is the place before the first Snapshot, which the reader's comparisons already treat right): `SnapshotId` documents 0, and two tests in `stale_reads.rs` read and change with no Snapshot kept.

2026-12-26 (decision review, with the user, continued): decision 2 reopened. Its rule (a read names the newest kept Snapshot, 0 with none kept; Unknown older than the oldest kept) refused good reads once 185 drops: a read across 90 days with no write, a read after such a drop followed by any write, a read whose own Snapshot was dropped with the next kept, and a read at a Snapshot a removed Calendar took. Compared with the user's ideas, an invariant of one Snapshot always kept (against ADR 0023's "and no other", a removed Calendar can take the newest, a new Local Store has none, only the Store Check can hold it) and `SnapshotId` as an enum (changes how 0 is written, fixes none of the cases); and with naming the read by the newest made and judging by the oldest kept (wrong where a removed Calendar leaves a gap). Chosen: a read names the newest Snapshot made (`sqlite_sequence`), and the drop records the newest Snapshot it took as the **History Horizon** (table `history_horizon`, written by 185); a read older than it is Unknown, a Two-Way Comparison from 311, one at it or newer goes through. Strongest con: one more row of state, which the drop must write (a box on 185; the Store Check's `kept_after_the_history_horizon` holds every kept Snapshot newer than it). Term approved: **History Horizon** (glossary). ADR 0023 and 0019 amended, 311 reworded. The two tests with no Snapshot kept are replaced by five in `stale_reads.rs`. Decision 2 approved so.

Decision 3 approved: Unknown stays checked first, the only safe order, as a comparison with versions gone would answer wrongly; 311 makes a read older than the History Horizon a Two-Way Comparison, and one newer than the newest made stays refused.

Decision 4 approved: reads stay in a Database Transaction dropped uncommitted, so the compiler holds that a read names the Snapshot of its own; its con, a writer on a second connection waiting without WAL, argues for WAL when one comes.

Decision 5 approved: the tests that compare reads around a write compare apart from the Snapshot, as they check what the window shows; `import_run.rs` names the earlier read's Snapshot, as `support::at_snapshot_of` does, in place of 0, which means no Snapshot made. That a reference is current again after an Undo is `stale_reads.rs`'s test.
