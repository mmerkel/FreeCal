# 197: The round-trip check at fetch: the Log names what couldn't be carried, and the Event's details warn

**What to build:** When an Incoming Sync fetches a CalDAV resource, FreeCal writes it back in memory, from what 175's reader took, with 176's writer, and compares the two texts (ADR 0017, "The round-trip check"). What would be lost goes to the Log and into a mark the Event's details show. Nothing else changes: the Event can be edited, deleted, moved and sent as any other. Old ticket 169 (`git show design/snapshot-line:.scratch/freecal-v1/issues/169-round-trip-check-at-fetch.md`) as written.

- **The comparison** (`ical/roundtrip.rs`, pure): both texts parsed only into components, properties, parameters and values with the `icalendar` crate, never with FreeCal's reader on both sides (it would share the reader's blind spots). It ignores folding, line endings, the letter case of names, order where the tree's canonical form ignores it, and what the writer sets fresh (`DTSTAMP`, `LAST-MODIFIED`, `PRODID`, `VERSION`, a default `CALSCALE`, the time zone definitions). A managed property's value may differ where the reader reads the same managed field from both texts (an Outlook `TZID` written as an IANA name, `RRULE` parts in another order). What 175's list of deliberate drops names may be missing, but for a lost time zone (decided 2027-01-01): a `TZID` FreeCal doesn't know, and the zone of the one time that had one beside a floating one, count as lost until 346 keeps them. Anything else missing was lost.
- **The Log:** one line per fetched resource that lost something, naming its Calendar, href and the names of the parts that couldn't be carried, never their values ("Untrusted content"). The RFC violations 175's reader returns go to the Log in the same place, one line per resource.
- **The mark:** a column of `caldav_server_object` beside the ETag, written in the same statement as the ETag after every fetch, so a later version that passes clears it. It goes with the row. Nothing reads it to decide on an edit, a send or a Conflict.
- **The details:** the core interface's Event carries whether its UID's resource has the mark, as it carries `hasGuests`; regenerate the TypeScript types. The Event's details say: "FreeCal couldn't read everything in this event. Changing it here may remove data that other apps stored in it." No toast, notification or chip mark.
- **Only CalDAV:** imports and ICS feeds have no check; Google's reader gets its own in 210.

Spec: "Event details"; "Untrusted content". ADR 0017 ("The round-trip check"). Layout: "Tables (end state)" (`caldav_server_object`); "Seams for `/tdd`", 1; "By ticket", 197.

**Blocked by:** 186, 187

**Status:** done

**Effort:** M

**Version:** 0.1

- [x] A resource that reads and writes back whole gives no Log line and no mark
- [x] Folding, line endings, letter case, order, `DTSTAMP`, `LAST-MODIFIED`, `PRODID`, `VERSION` and a renamed `TZID` don't count as lost
- [x] A part the reader leaves out (a reader stub that drops a property) gives a Log line naming it and sets the mark
- [x] What the list of deliberate drops names isn't reported, but for a lost time zone
- [x] An Event with a `TZID` FreeCal doesn't know, and one with only one floating time, give a Log line and the mark
- [x] A later fetch of a version that passes clears the mark
- [x] The details show the note for an Event whose resource has the mark; the Event can still be edited and deleted
- [x] The Log line holds names only, no values

## Comments

- 2027-01-01 (from the review of 242): the list of deliberate drops (`DROPPED`, `core/src/ical/read/mod.rs`) has one row, `VCALENDAR`, for everything outside the Events that has no row of its own there. The check must take it as the rule of each such property and component, or it reports each as lost. An unknown `VTIMEZONE` that an Event uses is still kept, and its loss is one to report.
- 2027-01-01 (from the review of 187): the list of deliberate drops holds the `TZID` of a start, end, recurrence ID or `EXDATE` whose zone FreeCal doesn't know, so as written this check wouldn't report it, though since 187 any edit of such an Event loses it on the server and other clients show another time. Until ticket 346 keeps it, this check should report it as lost.
- 2027-01-01 (from the review of 242): the Log lines of a fetched resource, RFC violations included, are written only where it holds Events (ADR 0017); "The Log" above keeps that, and a resource without Events has nothing to check. A `CALSCALE` other than `GREGORIAN` is reported as the RFC violation alone, but its row in the list of deliberate drops covers only `GREGORIAN`: the check must not report it as lost too.
- 2027-01-01, the user, before the run of part B, 192 to 18: a lost time zone is reported, in the Log and by the mark with its text as it is, in both cases 346 names. Strongest con, accepted: the text speaks of removed data, while the effect is that other apps may show the Event at another time.
- 2027-01-01 (build, in the run of part B, 192 to 18): Started from commit 5ab0880.
- 2027-01-01 (build): Built. Every CalDAV resource fetched that holds the Events of one UID is written back in memory and compared (`losses`, `core/src/ical/roundtrip.rs`). What is lost is one Log line, such as `FreeCal wouldn't write back everything that the CalDAV resource "/work/a.ics" of Calendar 2 holds: "VEVENT.DTSTART;TZID"`, and the mark `round_trip_loss` of the CalDAV table, which the Event's details show as decided.
  - **Decisions, for review** (the user was away):
    1. A part whose name isn't an iCalendar name (`X_FOO`), inside an Event, counts as lost. Alternative: the RFC violation alone, as for `CALSCALE`. Strongest con: the Log names it twice.
    2. A lost time zone counts in every time FreeCal writes without the zone it came with, so also in a `RECURRENCE-ID` or `EXDATE`, and for a UTC time beside a floating one (named without `;TZID`). Alternative: only the two cases 346 names. Strongest con: it goes further than the decision of 2027-01-01 says.
    3. After FreeCal sent an Event the mark is gone, as the server then holds what FreeCal wrote; a version FreeCal can't read leaves the mark of the last one it could. Alternative for the second: set the mark. Strongest con: an Event whose newer version FreeCal can't read says nothing of that in its details, only the Log does.
    4. A resource that becomes an Ignored Resource because another keeps its UID has the Log line too, though no mark. Alternative: log only what is kept. Strongest con: the line names a loss that can't happen until that resource takes the UID over.
    5. Where a resource holds several revisions of one Occurrence, each is compared, so what only an older one holds is named as lost. Alternative: compare the latest alone. Strongest con: old revisions are perhaps nobody's data, and the details warn of them.
    6. A resource without an ETag has its Log line again at every fetch, as the RFC violations do. Alternative: compare with the mark kept. Strongest con: a server without ETags repeats the lines at every Poll.
    7. A change of the mark alone sends the Signal "Occurrences changed", found by comparing the Calendar's marks before and after the Incoming Sync; no Snapshot is made. Alternative: send nothing, as the details are read afresh when opened. Strongest con: two more small reads in every Incoming Sync that fetches or removes something.
    8. The note has a warning sign, whose name for screen readers is "Warning" (a new text). Alternative: no sign. Strongest con: it looks more alarming than the other lines.
  - **Builds on:** 194, decision 6 (a resource whose ETag FreeCal holds writes no Log lines again).
  - **Near misses:** the check takes about 0.16 ms for a small Event in a release build, some seven times the reading of it, inside the Incoming Sync's Database Transaction: about 1.6 s more in the First Sync of 10,000 resources.
  - **Fixed on the way:** the `VTIMEZONE` of a zone FreeCal doesn't know whose `TZID` is escaped (`Foo\, Bar`) was kept but not written back, as the writer compared the escaped text (`tzid_of_kept_zone`, `core/src/ical/mod.rs`). The check found it.
  - **New terms.** Glossary: **Round-Trip Loss**, a part of a CalDAV resource that FreeCal wouldn't write back as the server holds it. Code only: `losses`, `Resource`, `Vevent`, `Losses` (`roundtrip.rs`), `reads_as_time`, `read_written`, `write_and_read` (reader and writer), `round_trip_loss` (`roundTripLoss` in the window), `round_trip_loss_line`, `LOGGED_LOSSES`, `uids_with_round_trip_loss`.
  - **Layout plan:** as it says; nothing amended. ADR 0017, "The round-trip check", now names the lost time zone.
  - **Tests:** `roundtrip.rs`, where the reader stub is the reader's result with a part taken out, so the path from that loss to the Log and the mark is tested with the lost time zones in `core/tests/caldav_sync.rs` (`round_trip`); `App.events.test.ts`. Switched-off tests: none.
  - **Follow-up tickets:** none.
  - **Conformance Breaches:** none
- 2027-01-01: Review of 5ab0880..c0592d5, in the run of part B, 192 to 18.
  - **Fixed, serious:**
    - The check took quadratic time: 1,000 `EXDATE` lines held the Local Store for 1.3 s, 8,000 for a minute, and a hostile resource for longer (repeated parameters, one zone under many names). Parts are now looked up, not searched for (`Places`), and the check builds no fresh `VTIMEZONE` (`Vtimezones::Kept`).
    - The Log line could hold a piece of an Event's text, as a badly folded description leaves a line whose "name" is part of it (`MüLLER,ANNA`), against ADR 0021. Such a name is now `(invalid name)`, tested to the Log with a server's answer. A piece that is a valid name is kept and written back, so never logged as lost.
  - **Fixed, the near miss:** the check ran inside the Database Transaction, where every read and change of the window and the syncs of other Calendars wait for the Local Store. It now runs before it (`CheckedResource::all`), for the Sender's read-back too. It reads each resource a second time: 0.13 ms for the check of a small Event, 0.03 ms for a reading (release build), so 10,000 resources hold the store about 1.3 s less.
  - **Fixed, decision 6:** the repeated line could fill the Log (1 MB, then it starts empty) and is against ADR 0021, "Once per finding". A resource without an ETag that has the mark already, or is an Ignored Resource FreeCal has read, has no second line (`losses_known`). 194's decision 6 is about a held ETag and isn't touched. Strongest con: a further loss in a marked resource without an ETag isn't logged.
  - **Fixed, smaller:** an unknown `TZID` on what is written as a date was taken for a lost time zone; the column has no default, so each writer states the mark; the losses are held once; comments, ADRs 0017 and 0019, `GLOSSARY.md`, `CODING_STANDARDS.md` and the spec say what the mark is and what reads it.
  - **Decision 3 is right:** after a successful write the server holds what FreeCal wrote, and a write answered without an ETag is read back and checked. The Log named the loss at the fetch. Strongest con: after the edit nothing in the details says that something was removed.
  - **Declined:** an Exception in another zone beside an older revision is named as a whole lost `VEVENT` though it is written (rare, and the older revision sets the mark anyway, decision 5); the cache of built `VTIMEZONE`s grows with each name of a zone that FreeCal really writes (older than this ticket, and only for what is stored); the check repeats some of the reader's rules (on purpose, so as not to share its blind spots); `DROPPED` is read by tests alone.
  - **Rules from changed decisions** (a lost time zone is lost, all else a precise rule drops may be missing). Still accepted as missing: a `VCALENDAR` or `VTIMEZONE` inside a `VEVENT`; `DTSTAMP`, `LAST-MODIFIED`, `DURATION`; second copies of a once-only property; an unreadable `DTEND`; `SCHEDULE-STATUS`; the parameters `VALUE` and `TZID`, but for a lost time zone (`zone_lost`); the calendar level, but for the `VTIMEZONE` of a zone FreeCal doesn't know that an Event uses.
  - **Decisions still for review:** 1 (its name is no longer shown), 2, 4, 5, 7 and 8 as the build wrote them; 3 and 6 as above.
  - **Stop test:** no `Stop:` and no `Near miss:` line; each decision is confined to a few places.
  - **New terms,** beside the build's. Glossary: **round-trip check**, the comparison ADR 0017 describes; **lost time zone**, a time FreeCal would write without the zone it came with. Code only: `roundtrip`, `compare`, `paired`, `whole`, `zone_lost`, `managed_field`, `unknown_zones`, `unknown_tzids` (not listed by the build); `Places`, `shown`, `Vtimezones`, `CheckedResource`, `losses_known` (from the review).
  - **Follow-up ticket:** 354, the other Log lines of a resource without an ETag repeat at every sync; they did before this ticket.
  - Conformance Breaches: ended by the build, which said none: a `TZID` written without the `VTIMEZONE` kept for it, where the `TZID` is escaped.
- 2027-01-01, the user: **Round-Trip Loss**, **round-trip check** and **lost time zone** approved for the glossary.
- 2027-01-01, the user, on the decisions the part's report listed to keep as built: ok, they stay, the internal ones and the code names of the comments above included.
