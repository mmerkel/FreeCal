# 297: The user decides on Exceptions that name no Occurrence

**What to build:** From the grilling of ticket 291 (with the user, 2026-12-21, Q8); a grilling; what it decides is built by new tickets. Exceptions that name no Occurrence of their rule, or whose Recurring Event is missing, are kept today as single-kind Exceptions (ADR 0022), which every Occurrence rule has to allow for. They would move to FreeCal's outer edge instead: the user decides, per Event, whether such an Exception becomes a separate Event or is deleted, so the user's current Entry Versions never hold one.

- **The user's design:** ask per Event, with "from now on always create a separate Event" and "from now on always delete"; the setting (no decision / always separate / always delete) as an app option or a Calendar option. The incorrect form stays as Incoming Sync Entry Versions; FreeCal makes it current as a separate Event and opens a generalized Conflict of the kind "invalid Exception" (298) pointing to both, as long as no setting decides. Read-only Calendars handled the same way. For an Event with guests, allow delete or separate for now; the attendee feature deals with it later.
- **Points from the grilling (Claude):**
  - The invariant "the user's current Entry Versions hold no such Exception" goes to the Store Check, so the rules can rely on it.
  - A rule: an Event with an open Conflict isn't sent, or the separate Event would reach the server before the user decided.
  - In a Read-only Calendar and for guests, either choice is a lasting difference from the server, which the next Incoming Sync must not undo or repeat.
  - Deleting under RFC 6638 may send a decline to the organizer.
  - "Always separate" can make duplicates when the server later delivers the Recurring Event or the Occurrence.
  - A Recurring Event not yet arrived (the First Sync's pages, until ticket 194) isn't missing; such Exceptions stay as they are until the Calendar is complete.
- **What it would simplify in 291 to 296** (built first, 2026-12-21): the counts' none path (`#askScope`, 296), the single-kind Exception's tests of the Occurrence Version (292, 294, 296) and the rule that one is deleted alone (295). Their design stays.
- **To decide:** the setting's place (app or Calendar), the dialog, which of the two choices is offered where, and whether "always" can be taken back.

Spec: "Sync" (to be written). ADR 0022 (would be amended). Layout: "Not scheduled", 297.

**Blocked by:** 298

**Status:** needs-triage

**Effort:** S

- [ ] The design discussed with the user and recorded here
