# 230: Rescue from a Local Store Malfunction

**What to build:** Since ADR 0021's amendment of 2026-11-29, a Local Store Malfunction stops FreeCal (ticket 229), and the user mends it by hand: deleting the Local Store and syncing again, or importing a Backup. This ticket rescues what can be rescued from inside FreeCal. Needs a grilling before it is built. Ticket of 2026-11-29, from the grilling after the review of 225.

- A dialog says what can't be read (Calendar, Event, field) and what the user can do, in place of a bare stop.
- Remedies to weigh, all losing the Unsent Changes of what they mend: reload a Calendar from the server (empty it and run a First Sync), restore a Calendar from a Backup (ticket 11), for a Local Calendar only the Backup; possibly per Event.
- Options set aside on 2026-11-29, to take up again: the damaged Event held back from the Outgoing Sync and left out of the grid; healed when the server sends a new version; a Sync Error "Calendar damaged"; detection on read with the mark stored.
- A FreeCal that stops at every start because the damage is read at startup needs a way in.

Spec: "Untrusted content". ADRs 0023 (option E), 0021.

**Blocked by:** 229, 11

**Status:** needs-triage

**Effort:** M

**Version:** unassigned

- [ ] Grilled with the user; the decisions recorded in ADR 0021 or a new ADR
- [ ] A Local Store with a damaged Event opens to the dialog, and each remedy mends it

## Comments

From the grilling of 2026-11-29 after the review of 225. Strongest con of leaving it for later: until it is built, a damaged value read at startup locks the user out of FreeCal, with only a by-hand way back.
