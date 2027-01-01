# 346: A pinned Event's times go back with the zone they came with

**What to build:** FreeCal pins an Event (ADR 0007) in three cases: both its times came floating, one of them did, or a time came with a `TZID` FreeCal doesn't know. Since 187 the writer writes all three floating, as the Local Store doesn't say which it was. Only the first came so. In the other two an edit of the title alone replaces a time with a zone by a floating one on the server, and other clients then show the Event at another time. Nothing tells the user: the details only say that the original has no time zone, which is untrue for an unknown `TZID`.

- **The reader keeps what came:** the `TZID` of a start, end, recurrence ID or `EXDATE` whose zone FreeCal doesn't know, and of the one end that had a zone beside a floating one, in the Unimplemented Fields, as the unknown parameter of its property. It leaves `DROPPED` for these cases. The `VTIMEZONE` of an unknown `TZID` then stays too, as it is kept wherever the Unimplemented Fields name it (ADR 0017).
- **The writer** writes a pinned Event's wall time with the kept `TZID`, otherwise floating.
- **A change of the time** drops the kept `TZID`s, as it ends the pin; so does a move to another Calendar. Both write the Pinned Zone (ADR 0007, rule 4).
- **To settle:** the end that came in UTC (`Z`) has no `TZID` to keep; the `UNTIL` beside a start with an unknown `TZID` is in UTC.
- **The note** of the details and the editor (`event.pinnedZone`) says for an unknown `TZID` that FreeCal doesn't know the time zone, not that there is none.

Spec: "Time zones and locale"; "Untrusted content". ADRs 0007, 0017, 0021.

**Blocked by:** 187

**Status:** needs-triage

**Effort:** M

**Version:** 0.4

- [ ] An Event with a start and end in a `TZID` FreeCal doesn't know, renamed in FreeCal, has on the server the same `DTSTART`, `DTEND` and `VTIMEZONE` as before (against Radicale)
- [ ] The same for an Event with one floating end and one with a zone
- [ ] A change of its time, or a move to another Calendar, writes both ends in the Pinned Zone, with no trace of the old `TZID`
- [ ] The recurrence IDs, `EXDATE`s and `UNTIL` of a Recurring Event with an unknown `TZID` go back naming the same Occurrences
- [ ] What is written reads back the same, in the Store Check too
- [ ] The details tell an unknown time zone from none

## Comments

- 2027-01-01: From the review of 187 (its decisions 2 and 3). ADR 0021 (2026-11-29) asks that a loss of what the server holds fails or is shown. Strongest con: it reverses decision 6 of ticket 175, which the user approved on 2026-11-28 (the server's zone name is lost on the next write), and adds code to the reader, writer and edits for rare Events. Smaller alternative: keep the loss, and name it in the details before the user edits, with ticket 197's mark, whose comparison now takes the dropped `TZID` as deliberate. Ticket 247 asks about the same times ("they have a zone, so floating would be wrong"); its answer may change this ticket.
- 2027-01-01, the user: not for 0.1, maybe 0.4; still to be triaged. To see whether the user's own Events bump into this, ticket 336's check of their Google exports also counts Events with a `TZID` FreeCal doesn't know and those with only one floating time. If there are any, whether this moves into 0.1 is decided with the user before the import.
