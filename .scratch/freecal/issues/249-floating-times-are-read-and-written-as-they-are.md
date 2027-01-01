# 249: Floating times are read, compared and written as they are

**What to build:** An import and an Incoming Sync keep an Event's floating times instead of pinning them, and the writer writes them without a zone, also after the user changed the time.

- **Recurrence:** the Repeat Rule's `UNTIL`, the Excluded Dates and the Normal Form of a floating Recurring Event are wall times without a zone. A floating recurrence ID beside one has the form RFC 5545 asks for (3.8.4.4) and stays as obtained, so `RecurrenceId::conforming_to` no longer gives it a zone, and the reader's exception for pinned starts goes (`conform_recurrence_ids`).
- **The Event Comparison** takes floating and zoned times as ticket 247 decides.
- **Pinning stays** only for what ticket 247 leaves to it (recommended there: times in a zone FreeCal can't map); the zones kept per UID (`PinningZones`) go as far as nothing needs them.

Spec: as ticket 247 leaves it. ADRs 0007, 0012.

**Blocked by:** 248

**Status:** needs-info

**Effort:** M

**Version:** unassigned

- [ ] An imported and a synced Floating Event are stored without a zone, and changing only the title, or the time, writes it back without one
- [ ] An Exception stored alone with a floating recurrence ID joins its floating Recurring Event, also when the Display Time Zone changed in between, or when the Exception itself was moved to a time with a zone
- [ ] A floating Recurring Event's `UNTIL` and Excluded Dates read and write without a zone
- [ ] The tests that expect floating times to be pinned expect them kept, except for what ticket 247 leaves pinned
- [ ] A move to a Calendar that can't hold floating times writes the zone ticket 247 decides

## Comments

- 2026-12-02 (with the user): a draft; waits for the decisions of ticket 247.
- 2026-12-03: ADR 0022 replaces the Normal Form: a floating Recurring Event's recurrence IDs and excluded dates are wall times without a zone, and `RecurrenceId::conforming_to` is the one step that gives the stored form (256, 257).
- 2027-01-01 (with the user, from 186's question): 186 rewrites floating times in the Unimplemented Fields (`RDATE`, the `UNTIL` and `EXDATE`s of a rule FreeCal can't expand) into the Pinned Zone where an edit gives a pinned Event's times their zone. Here that step goes, or serves where the user gives a Floating Event a zone; whatever 247 leaves pinned still needs it.
