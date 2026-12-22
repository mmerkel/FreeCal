# 295: Deletes and counts made on a stale read are refused

**What to build:** From the grilling of ticket 291 (with the user, 2026-12-21), split from 294 for size. The deletes and the Scope Prompt's counts take the Occurrence Reference too, and are refused like the edits in 294, so no operation on an Occurrence goes ahead on a stale read.

- **The operations:** `delete_event`, `delete_occurrence`, `exception_counts` and `reschedule_exception_counts` (`core/src/lib.rs`) take the reference; the same order of checks as 294 (`EventNotFound`, then `ChangedSinceRead`).
- **The counts:** checked in their read, so the Scope Prompt never shows counts for an Occurrence changed since the user read it.
- **Deleting a whole Recurring Event** (`delete_event` on a Recurring Event or an Exception of the kind Exception) deletes every Exception it has, also one that arrived after the read, which no reference covers. Accepted (decided with the user, 2026-12-21): the user asked to delete the whole series, and one Undo takes it back. A test states it.
- **The window:** passes the reference through.

Spec: "Creating and editing Events". ADR 0021. Layout: "By phase", 295.

**Blocked by:** none

**Status:** ready-for-agent

**Effort:** M

- [ ] Each of the four operations is refused with `ChangedSinceRead` after a change since the read, writing nothing (a core test per operation)
- [ ] Deleting a whole Recurring Event deletes an Exception added after the read (a core test naming the decision)
- [ ] The window hands back the reference it read for every delete and count

## Comments

2026-12-22: Blocked by 294 no more, with the user: 294's code is in place, and 294 stays open only for its test of a change to Unimplemented Fields only, which waits on 186. This ticket still builds on 294's Occurrence Reference.
