# 188: The server's Current-Version Mark: an Incoming Sync records what the server holds

**What to build:** The server's side of the Calendar History (ADRs 0019, 0023): the server's Current-Version Mark, so that the Local Store holds what each Calendar's server last had as Event Versions. Old ticket 151 (`git show design/snapshot-line:.scratch/freecal-v1/issues/151-servers-current-version-mark.md`) as written. Propagate still decides what the user's side takes until 189, and the Sender still reads the Unsent Changes until 192.

- **The mark:** `event.server_version`, a composite foreign key (`id`, `server_version`) to `event_version` (`event`, `id`) (`DEFERRABLE INITIALLY DEFERRED`; decided 2026-12-13, review of the design), on 270's Event row, so it can only name a version of its own Event, and so one per Event by construction; moving it updates the Event's row, never the version. An Event Version both sides agree on is one row named by both marks (ADR 0023, "Two Current-Version Marks"). No trigger protects it: the foreign key keeps the version (changed 2026-12-13, replacing `event_version.server_mark` and its delete trigger).
- **An Incoming Sync**, in its Database Transaction: what Propagate takes in is its Incoming Sync Snapshot (179), and the server's marks move to the fetched versions, with their ETags. The marks move only in that Database Transaction (ADR 0019, "The invariant"). The First Sync's pages, until 194, do the same: their versions carry the server's mark.
- **An Outgoing Sync. Glue until 192, named:** each send of a UID that succeeds moves, in the Database Transaction that stores its new ETag, the server's marks of that UID to the user's versions that were sent. No Snapshot is made for it.
- **The stored ETag** is written in the same Database Transaction as the Event Versions with the server's mark it belongs to. A Server Object FreeCal can no longer read keeps its Event Versions and loses its ETag, as now.
- **Dropping** (185): `server_version` is one more entry in the drop's list of references; it keeps its Event Version, not the Snapshots around it.
- **The Store Check** gains: every stored ETag belongs to a UID with Event Versions carrying the server's mark, and every Event Version with the server's mark has a stored ETag where its Provider gives one.
- No change to what the user sees.

Spec: US-81; "Calendar History"; "Sync engine". ADRs 0023 ("Events, Event Versions and Version Spans", "Keeping and dropping", "Removing a Calendar"), 0019 ("The invariant", "Server Objects"). Layout: "Tables (end state)" (`event.server_version`, the Current-Version Marks); "By phase", P3, 188.

**Blocked by:** 185, 187, 222

**Status:** ready-for-agent

**Effort:** S

- [ ] `event.server_version`; a drop that would delete the version it names is refused at commit, and so is a mark naming another Event's version (a test that writes one by hand)
- [ ] After any Incoming Sync, the Event Versions with the server's mark read as the server's resources do (test against Radicale, also with Unsent Changes in the Calendar)
- [ ] The marks and ETags move in the Incoming Sync's Database Transaction only; one that changes nothing makes no Snapshot
- [ ] After a send that succeeds, the server's marks of its UID are on the versions sent
- [ ] An Event Version with the server's mark older than 90 days is kept, and the Snapshot it ended with is dropped
- [ ] The Store Check's new queries, each with a test that breaks it by hand
- [ ] The existing sync, send and undo tests pass unchanged
