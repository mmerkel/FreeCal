# 298: A Conflict has a kind

**What to build:** From the grilling of ticket 291 (with the user, 2026-12-21, Q4 and Q8); a grilling, before 190 builds the Conflict tables, which its outcome may change (190 and 191); what it decides is built by new tickets or by 190 and 191 amended. The Conflict generalized beyond a sync: one table for each case where FreeCal had to decide about an Event by itself, shown with the alternative until the user resolves it or Conflict Expiry ends it. A stale edit (291) and an incorrect Exception (297) open one, with a dialog opened by itself.

- **The user's design:** a kind column (an enum) on `conflict`: a sync Conflict, an invalid Exception, a stale edit. For a stale edit, the user's attempt is stored as an Entry Version without a Version Span or Snapshot, which `conflict_event_entry` points to explicitly, as it points to the Last Agreed Version (ADR 0019). Restoring it works as an Undo bringing back an Entry Version (ADR 0020).
- **Points from the grilling (Claude):**
  - One kind for invalid Exceptions, not one per reason, as the reason (no Occurrence, no Recurring Event) can be computed.
  - A scope edit or a move spans several UIDs or Calendars; one stale attempt may need several Conflicts, or one spanning them.
  - An Entry Version without a Version Span changes the definition of an Entry Version and the drop's and Store Check's invariants (185, 216): what refers to it keeps it, and only the Conflict does.
  - An Event with an open Conflict isn't sent (297).
  - A proposed definition: "a decision FreeCal made by itself about an Event, shown with the alternative until resolved, or 90 days".
- **A merge before the Conflict:** a stale edit could be combined by Field Group with the later change, as an Undo is (ADR 0020) and an Incoming Sync will be (198), and only open a Conflict where both changed the same Field Group. The Occurrence Version (294) is the base it needs. It would also take care of the spurious refusals 291 accepts: a server rewriting a change after it is sent, chiefly after working offline, and the same content with a new ETag.
- **What carries over from 291:** the reference, the version, the fingerprint, the check and the error; the window's reaction and the message text are replaced.

Spec: "Sync", "Conflicts" (to be amended). ADR 0019, ADR 0020 (would be amended). Layout: "Not scheduled", 298.

**Blocked by:** none

**Status:** needs-triage

**Effort:** S

- [ ] The design discussed with the user and recorded here
