# 188: The server's Current-Version Mark: an Incoming Sync records what the server holds

**What to build:** The server's side of the Calendar History (ADRs 0019, 0023): the server's Current-Version Mark, so that the Local Store holds what each Calendar's server last had as Entry Versions. Old ticket 151 (`git show design/snapshot-line:.scratch/freecal-v1/issues/151-servers-current-version-mark.md`) as written. Propagate still decides what the user's side takes until 189, and the Sender still reads the Unsent Changes until 192.

- **The mark:** `event_entry.server_version`, a composite foreign key (`id`, `server_version`) to `entry_version` (`event_entry`, `id`) (`DEFERRABLE INITIALLY DEFERRED`; decided 2026-12-13, review of the design), on 270's Event row, so it can only name a version of its own Event, and so one per Event by construction; moving it updates the Event's row, never the version. An Entry Version both sides agree on is one row named by both marks (ADR 0023, "Two Current-Version Marks"). No trigger protects it: the foreign key keeps the version (changed 2026-12-13, replacing `entry_version.server_mark` and its delete trigger).
- **An Incoming Sync**, in its Database Transaction: what Propagate takes in is its Incoming Sync Snapshot (179), and the server's marks move to the fetched versions, with their ETags. The marks move only in that Database Transaction (ADR 0019, "The invariant"). The First Sync's pages, until 194, do the same: their versions carry the server's mark.
- **An Outgoing Sync. Glue until 192, named:** each send of a UID that succeeds moves, in the Database Transaction that stores its new ETag, the server's marks of that UID to the user's versions that were sent. No Snapshot is made for it.
- **The stored ETag** is written in the same Database Transaction as the Entry Versions with the server's mark it belongs to. A Server Object FreeCal can no longer read keeps its Entry Versions and loses its ETag, as now.
- **The Store Check** gains: every stored ETag belongs to a UID with Entry Versions carrying the server's mark, and every Entry Version with the server's mark has a stored ETag where its Provider gives one.
- No change to what the user sees.

Spec: US-81; "Calendar History"; "Sync engine". ADRs 0023 ("Event Entries, Entry Versions and Version Spans", "Keeping and dropping", "Removing a Calendar"), 0019 ("The invariant", "Server Objects"). Layout: "Tables (end state)" (`event_entry.server_version`, the Current-Version Marks); "By ticket", 188.

**Blocked by:** 187, 222

**Status:** done

**Effort:** S

**Version:** 0.1

- [x] `event_entry.server_version`; a delete of the version it names is refused at commit, and so is a mark naming another Event's version (a test that writes one by hand)
- [x] After any Incoming Sync, the Entry Versions with the server's mark read as the server's resources do (test against Radicale, also with Unsent Changes in the Calendar)
- [x] The marks and ETags move in the Incoming Sync's Database Transaction only; one that changes nothing makes no Snapshot
- [x] After a send that succeeds, the server's marks of its UID are on the versions sent
- [x] The Store Check's new queries, each with a test that breaks it by hand
- [x] The existing sync, send and undo tests pass unchanged

## Comments
- 2026-12-15 (with the user, from the discussion of 277): `server_version` is the one value on `event_entry`'s row that changes (277); its trigger lets only that column through.
- 2026-12-31 (session 3 of the 0.1 plan): no longer blocked by 185, which isn't in 0.1; the line and the box about dropping moved there.
- 2027-01-01 (build): Started from commit 8e3e068.
- 2027-01-01 (build): Built: each Event Entry's row names the Entry Version the server holds (`event_entry.server_version`). An Incoming Sync moves the marks of each UID it takes in, or finds gone, right after Propagate, in its Database Transaction (`SnapshotWriter::server_holds_current`); a send moves them to the versions sent, in the one storing the new ETag (`server_took`), also where the user changed the Event meanwhile. Neither makes a Snapshot. Tests: `core/tests/server_mark.rs` (Radicale, compared with what a second FreeCal reads), the schema's, the Store Check's and the Sender's unit tests. The existing tests pass; only the one for a change made while its UID is sent gained a check of the mark.
  1. **Decision, for review:** the Store Check asks for more than "a stored ETag": a UID has a CalDAV Server Object, with or without an ETag, exactly when one of its Event Entries has the server's mark (`server_object_has_marks`, `marks_have_a_server_object`). An unreadable resource and a write answered without an ETag have none, and both keep their marks. Alternative: exempt by reason for the missing ETag, which isn't stored. Strongest con: an ETag lost by a bug isn't found, and a UID with marks on only some of its Event Entries isn't either.
  2. **Decision, for review:** an Incoming Sync reads the UID's current versions back after Propagate and marks those, as in 0.1 the user's side is then the server's. Alternative: Propagate returns what it wrote. Strongest con: it is only right while Propagate makes both sides equal; 189 replaces it.
  - **Builds on:** none.
  - **Near misses:** none.
  - **Layout plan:** no departure.
  - **New terms** (code only): `server_holds_current`, `server_took`, `move_server_marks` (new terms), and the two invariant names of decision 1 (new terms).
  - **Switched-off tests:** none. **Conformance Breaches:** none added or ended.
