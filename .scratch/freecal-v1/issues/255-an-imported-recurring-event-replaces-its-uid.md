# 255: An imported Recurring Event replaces everything with its UID

**What to build:** decided with the user on 2026-12-03, in the grilling on how recurrence IDs are stored and compared (ADR 0022). With "update existing", an imported Recurring Event replaces the stored Events with its UID, but keeps stored Exceptions that are Events of their own, stored alone or changing none of its Occurrences, and joins them to it (`Loaded::take`, `core/src/event/mod.rs`). Two of them can then be for one Occurrence, and an import follows another rule than an Incoming Sync, which replaces the whole UID.

- **One rule:** an imported Event that isn't an Exception, whether it repeats or not, replaces everything with its UID in the Calendar. An Exception the file has too is replaced by the file's, one it lacks ends, all in the import's Snapshot. An Exception imported alone (`Loaded::take_exception`) still adds or replaces its own Occurrence only.
- **The result says so:** the import's result counts the changed Occurrences that were removed, those the file has no Exception for, and the window shows the number where there are any (ADR 0021).
- The step that rewrites stored Exceptions as they join goes.

Spec: "Untrusted content". ADR 0022; ADR 0021. Layout: "By phase", P2, 255.

**Blocked by:** none

**Status:** ready-for-agent

**Effort:** S

- [ ] An Exception stored alone, then its Recurring Event imported without it, with "update existing": the Exception is gone, the Occurrence shows at the rule's time, and the result counts one removed (test through the core interface, written first and failing)
- [ ] The same where the file has its own Exception for that Occurrence: the file's shows, and none counts as removed
- [ ] Two Exceptions stored alone that are one Occurrence of the Recurring Event that arrives leave at most one
- [ ] "Skip" and "copy" leave the stored Events as they are
- [ ] An Undo of the import brings the removed Exceptions back
- [ ] The window shows the number removed, through `t`, and nothing about it when there is none

## Comments

- 2026-12-03 (with the user): reverses the part of ticket 88 by which an Exception stored alone stays and joins. Strongest con, accepted: after an invitation to one moved Occurrence, an older file of the whole Recurring Event moves that Occurrence back. It happens only with "update existing", the result says so and an Undo brings it back.
