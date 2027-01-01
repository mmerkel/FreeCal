# 197: The round-trip check at fetch: the Log names what couldn't be carried, and the Event's details warn

**What to build:** When an Incoming Sync fetches a CalDAV resource, FreeCal writes it back in memory, from what 175's reader took, with 176's writer, and compares the two texts (ADR 0017, "The round-trip check"). What would be lost goes to the Log and into a mark the Event's details show. Nothing else changes: the Event can be edited, deleted, moved and sent as any other. Old ticket 169 (`git show design/snapshot-line:.scratch/freecal-v1/issues/169-round-trip-check-at-fetch.md`) as written.

- **The comparison** (`ical/roundtrip.rs`, pure): both texts parsed only into components, properties, parameters and values with the `icalendar` crate, never with FreeCal's reader on both sides (it would share the reader's blind spots). It ignores folding, line endings, the letter case of names, order where the tree's canonical form ignores it, and what the writer sets fresh (`DTSTAMP`, `LAST-MODIFIED`, `PRODID`, `VERSION`, a default `CALSCALE`, the time zone definitions). A managed property's value may differ where the reader reads the same managed field from both texts (an Outlook `TZID` written as an IANA name, `RRULE` parts in another order). What 175's list of deliberate drops names may be missing, but for a lost time zone (decided 2027-01-01): a `TZID` FreeCal doesn't know, and the zone of the one time that had one beside a floating one, count as lost until 346 keeps them. Anything else missing was lost.
- **The Log:** one line per fetched resource that lost something, naming its Calendar, href and the names of the parts that couldn't be carried, never their values ("Untrusted content"). The RFC violations 175's reader returns go to the Log in the same place, one line per resource.
- **The mark:** a column of `caldav_server_object` beside the ETag, written in the same statement as the ETag after every fetch, so a later version that passes clears it. It goes with the row. Nothing reads it to decide on an edit, a send or a Conflict.
- **The details:** the core interface's Event carries whether its UID's resource has the mark, as it carries `hasGuests`; regenerate the TypeScript types. The Event's details say: "FreeCal couldn't read everything in this event. Changing it here may remove data that other apps stored in it." No toast, notification or chip mark.
- **Only CalDAV:** imports and ICS feeds have no check; Google's reader gets its own in 210.

Spec: "Event details"; "Untrusted content". ADR 0017 ("The round-trip check"). Layout: "Tables (end state)" (`caldav_server_object`); "Seams for `/tdd`", 1; "By ticket", 197.

**Blocked by:** 186, 187

**Status:** ready-for-agent

**Effort:** M

**Version:** 0.1

- [ ] A resource that reads and writes back whole gives no Log line and no mark
- [ ] Folding, line endings, letter case, order, `DTSTAMP`, `LAST-MODIFIED`, `PRODID`, `VERSION` and a renamed `TZID` don't count as lost
- [ ] A part the reader leaves out (a reader stub that drops a property) gives a Log line naming it and sets the mark
- [ ] What the list of deliberate drops names isn't reported, but for a lost time zone
- [ ] An Event with a `TZID` FreeCal doesn't know, and one with only one floating time, give a Log line and the mark
- [ ] A later fetch of a version that passes clears the mark
- [ ] The details show the note for an Event whose resource has the mark; the Event can still be edited and deleted
- [ ] The Log line holds names only, no values

## Comments

- 2027-01-01 (from the review of 242): the list of deliberate drops (`DROPPED`, `core/src/ical/read/mod.rs`) has one row, `VCALENDAR`, for everything outside the Events that has no row of its own there. The check must take it as the rule of each such property and component, or it reports each as lost. An unknown `VTIMEZONE` that an Event uses is still kept, and its loss is one to report.
- 2027-01-01 (from the review of 187): the list of deliberate drops holds the `TZID` of a start, end, recurrence ID or `EXDATE` whose zone FreeCal doesn't know, so as written this check wouldn't report it, though since 187 any edit of such an Event loses it on the server and other clients show another time. Until ticket 346 keeps it, this check should report it as lost.
- 2027-01-01 (from the review of 242): the Log lines of a fetched resource, RFC violations included, are written only where it holds Events (ADR 0017); "The Log" above keeps that, and a resource without Events has nothing to check. A `CALSCALE` other than `GREGORIAN` is reported as the RFC violation alone, but its row in the list of deliberate drops covers only `GREGORIAN`: the check must not report it as lost too.
- 2027-01-01, the user, before the run of part B, 192 to 18: a lost time zone is reported, in the Log and by the mark with its text as it is, in both cases 346 names. Strongest con, accepted: the text speaks of removed data, while the effect is that other apps may show the Event at another time.
