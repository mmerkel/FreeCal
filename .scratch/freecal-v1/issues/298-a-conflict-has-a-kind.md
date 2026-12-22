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

**Status:** done

**Effort:** S

- [x] The design discussed with the user and recorded here

## Comments

**2026-12-22, decided in the grilling (with the user):** no kind of Conflict. The body above is the starting point, not what is built; nothing is built from this ticket.

- **Incoming syncs stay as ADR 0019 has them:** the server's version is current at once and the Conflict keeps the user's (ADR 0019's reasons: FreeCal never guesses, sync never waits, the Calendar shows what the colleagues see). Dropped with it: "An Event with an open Conflict isn't sent" (297 decided ADR 0022 stays; no invalid-Exception kind).
- **A Stale Edit is no Conflict** (Q24): it is combined by the Field Groups, with the Occurrence Version as the base (Q4); on a clash, or an Event deleted meanwhile (Q29), the editor asks at once in an Editor Notice (new glossary term, approved), with "Save mine anyway", "Take the current version" and "Compare" (Q28, 205's view of two sides). A clean combine closes the editor with a toast (Q30). A drag on a stale read opens the editor with the drag in its draft (Q27). Why: the user is there when a Stale Edit happens, unlike an Incoming Sync; a closed or crashed window loses this draft as it loses any. The design as a Conflict of its own kind (kind column, the attempt as an Entry Version without a Version Span, a restore that isn't an Undo, Q2 and Q5 to Q21) was worked out and dropped: more work, more risk (ADR 0019, Considered Options).
- **"Save mine anyway" wins by the Field Groups** (Q26 a), and so does "Undo all over the later changes" (Q36 c): one rule for "my side wins" (ADR 0020 amended; 300).
- **The sync Conflict's design reverted to 190 and 191 as written**, after the user's review of what the Stale-Edit Conflict had added: Calendar and UID stay on `conflict`, no `users_version`, any change of the user's own resolves the Conflict, "Restore my version" stays an Undo of the Incoming Sync Snapshot. Kept: the editor of an Event in Conflict shows an Editor Notice saying saving ends it (Q33, 205); "Restore my version" also from the Event's History (Q34, 205 and 191); a later server change to an Event in an open Conflict is followed and the Conflict stays (Q12, ADR 0019). The chip's marker (Q22) is 204's badge, already planned.
- **New terms (approved):** Stale Edit (glossary, Internals), Editor Notice (glossary, Language). Dropped with the Conflict kind: `users_version`, the `user_action` value `restored`.
- **The work:** 300 (core, winning by Field Group, S), 302 (core, a Stale Edit combined or asked about, M), 291 rewritten (window, the editor, M), 301 (window, the grid, S), in that order after 296, each sized for one `/implement-redesign` session; 205 amended. freecal-v2's 04: choosing per Field Group in the Conflict view (Q16 a).
