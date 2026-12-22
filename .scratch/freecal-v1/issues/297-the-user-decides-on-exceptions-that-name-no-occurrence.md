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

**Blocked by:** none

**Status:** done

**Effort:** S

- [x] The design discussed with the user and recorded here

## Comments

**Decided (grilling with the user, 2026-12-22): ADR 0022 stays as it is; nothing is built.**

- **An Exception that names no Occurrence of its rule** stays its Recurring Event's (ADR 0022). Moving it to the outer edge would add a dialog, a setting and a kind of Conflict to save branches 291 to 296 have already built and tested; every other client shows such an Exception in some form. So 298 needs no "invalid Exception" kind (298 is being grilled separately), and 297 is no longer blocked by it. Strongest con, accepted: every Occurrence rule keeps the "names no Occurrence" branch for good.
- **An Exception without its Recurring Event, or whose rule FreeCal can't read,** stays an Event of its own. RFC 4791, 4.1 allows the first (an attendee invited to one Occurrence), so it isn't broken input.
- **Exceptions beside an Event that doesn't repeat** stay as ADR 0022 has them: stored as the server has them, both Current-Version Marks agreeing, split into single Events with new UIDs before the user's first change to the UID. RFC 5545 defines a recurrence ID only for an Occurrence of a recurring component, and RFC 4791, 4.1 allows Exceptions alone only where that Event is absent, so the form means nothing, though no sentence forbids it by name.
  - Considered: the user's design, rectifying at once into a Recurring Event that repeats once, kept beside the server's form stored without a Version Span and carrying the server's mark (as a Server Event Merge stores the server's version). It keeps the Event Entries and their kinds and would make "no Exceptions beside an Event that doesn't repeat" a Store Check invariant. Rejected for now: the derived "what to send" (ADR 0019) would send the rectification at once, a write only to repair that ADR 0022 rejects, unless sending compares with the rectified server's version; the window would show a single Event as repeating and ask the scope question for a series of one; after the first change the server holds a series of one with Exceptions that name no Occurrence, which other clients read worse than single Events; an Exception whose recurrence ID is the start would hide the Event's own content.
  - Considered: rectifying at once by the split. Same outcome on the server as today, but needs the same rule for what is sent, and the new UIDs make the two forms different Event Entries.
- **A general repair mechanism** (as for two UIDs in one CalDAV resource) isn't built now: no server is known to produce these shapes. The idea is kept as `.scratch/freecal-v2/issues/03-rectified-versions-for-broken-server-shapes.md`.
