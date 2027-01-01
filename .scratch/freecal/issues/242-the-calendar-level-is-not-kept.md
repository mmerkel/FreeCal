# 242: The calendar level of a text isn't kept in the Unimplemented Fields

**What to build:** ADR 0017, as amended on 2026-12-02 ("What is in the tree", "What the reader can't represent exactly"). Since ticket 216, the iCalendar reader keeps what a text holds at the calendar level as an `ical:VCALENDAR` entry in the Unimplemented Fields of the text's single Event or Recurring Event, or of its earliest Exception. That covers properties such as `X-WR-CALNAME` and components such as a `VTODO`. The writer writes the entry back outside the `VEVENT`s. Nothing at the calendar level is kept any more, except a `VTIMEZONE` whose `TZID` FreeCal doesn't know, which stays an `ical:VTIMEZONE` entry on each Event using it.

- **The reader** (`read_roots`, `core/src/ical/read/mod.rs`) leaves out every calendar-level property and every component other than `VEVENT` and `VTIMEZONE`, whatever the number of UIDs. `calendar_level_holders` goes. The module comment says the new rule.
- **What it reports:** the reader returns the names of what it left out at the calendar level, without values. It leaves out of that list what the writer sets fresh (`VERSION`, `PRODID`, known `VTIMEZONE`s), `METHOD` and `CALSCALE:GREGORIAN`. The import and the Incoming Sync write one Log line per text that has any, at `warn` (ADR 0021: a value left out), built by a function of its own beside `log_violations` that a test checks (ADR 0021, "Tested"). Only a Log line, by decision (ADR 0017, Consequences). A `CALSCALE` other than `GREGORIAN` is an `RfcViolation`, as RFC 5545 defines no other.
- **The Property Rules** (`PROPERTIES`, `core/src/ical/mod.rs`): the `VCALENDAR` row drops the calendar level always. Its reason says why: it describes the calendar the text came from, not its Events. Calendar-level rows stay only where another reader still asks for them, such as the round-trip comparison's list of what the writer sets fresh. `CALENDAR_LEVEL` keeps only `VTIMEZONE` or goes, whichever reads more plainly.
- **The writer** (`write_resource`, `core/src/ical/write/mod.rs`) writes the calendar level from `VERSION`, `PRODID` and the `VTIMEZONE`s alone. `calendar_level` goes. An `ical:VCALENDAR` entry in a tree is `LeftOut::Misplaced`, as the reader never puts one there.
- **Tests:** the reader's tests of where the calendar level sits (`core/src/ical/read/tests.rs`, from `calendar_level` on) become tests that it is left out and reported. The writer's test of a calendar level on another Event becomes one of a misplaced `ical:VCALENDAR` entry. The comparison's test that names `ical:VCALENDAR` (`core/src/comparison/tests.rs`) loses that row. The round-trip check of the servers' texts (`server_texts.rs`) still finds nothing lost.

Spec: "Untrusted content"; "Import/export". ADR 0017; ADR 0021 (case 3, and the exception ADR 0017 names). Layout: "By ticket", 242.

**Blocked by:** none

**Status:** done

**Effort:** S

**Version:** 0.1

- [x] The reader keeps nothing of the calendar level but the `VTIMEZONE`s of unknown `TZID`s, for one UID and for several
- [x] What it left out is returned by name; the import and the Incoming Sync write one Log line per text, through a tested function; nothing the writer sets fresh, no `METHOD` and no `CALSCALE:GREGORIAN` is in it
- [x] A `CALSCALE` other than `GREGORIAN` is reported as an RFC violation
- [x] The writer writes no calendar level from the tree; an `ical:VCALENDAR` entry is `LeftOut::Misplaced`
- [x] `calendar_level_holders` and the writer's `calendar_level` are gone; the Property Rules say the new rule
- [x] The round-trip check passes on every text in `server_texts.rs`; every test that passed before passes or is rewritten to the new rule
- [x] A `CALSCALE` other than `GREGORIAN` is reported as an RFC violation alone, not also in the list of what was left out (decision 2)
- [x] A CalDAV resource that holds no Events, such as one with only tasks, writes no Log line about what it holds, neither what was left out nor RFC violations; tested with a server that gives no sync token (decision 4)

## Comments

- 2026-12-02 (with the user): written `ready-for-agent`, run before 186, so that the tree is never stored with calendar-level entries and 186 needs no rule leaving them out of a new Exception. Strongest con, accepted: a calendar-level property another client wrote into a CalDAV resource is lost on FreeCal's next write of it, with only a Log line. No server text FreeCal is tested with holds one.
- 2027-01-01: Started from commit 1c1090b.
- 2027-01-01 (built by `/implement-ticket` in a `/run-part` run, the user not in the loop):
  - Built: the reader keeps of the calendar level only the `VTIMEZONE` of a `TZID` FreeCal doesn't know, on each Event whose tree uses it, and returns the names of the rest (`ReadFile::left_out_of_calendar_level`, `core/src/ical/read/mod.rs`). The import's preview and the reading of a CalDAV resource write them as one `warn` line (`log_left_out_of_calendar_level`), names and source escaped and cut, at most 20 names. The writer writes `VERSION`, `PRODID` and the `VTIMEZONE`s alone; an `ical:VCALENDAR` entry of any form is `LeftOut::Misplaced`. `CALENDAR_LEVEL` is gone.
  - Decision 1, for review: a `VCALENDAR` or `VTIMEZONE` inside a `VEVENT`, as a component or a property, is left out and reported as an RFC violation (Property Rules `VEVENT.VCALENDAR` and `VEVENT.VTIMEZONE`). Without it the reader would itself put an `ical:VCALENDAR` in a tree, which the writer calls misplaced. Alternative: keep them as any unknown component. Con: the ticket doesn't ask for it, and that content is lost with only an `info` line.
  - Decision 2, for review: a `CALSCALE` other than `GREGORIAN` is both an RFC violation and in the list of names, as the ticket's list leaves out `CALSCALE:GREGORIAN` only. Alternative: the violation alone. Con: two Log lines say one thing.
  - Decision 3, for review: a `VTIMEZONE` of an unknown `TZID` that no Event's tree uses is in the list as `VTIMEZONE`, as it is neither kept nor written fresh. One whose `X-LIC-LOCATION` names a zone FreeCal knows isn't. Alternative: never list a `VTIMEZONE`. Con: a line for an unused definition, which nobody misses.
  - Con of the ticket's own rule, for the user to know: in a CalDAV Calendar that holds tasks too, each fetched resource with only a `VTODO` writes one `warn` line, possibly many in a First Sync, though FreeCal never writes that resource.
  - Fixed on the way: a component in a `VEVENT` whose name isn't one (`X_F`) was reported as left out but went into the tree; it is now left out.
  - Found, not fixed, older than this ticket: a text with several `VCALENDAR`s one after the other, which RFC 5545 (3.4) allows, is refused as no calendar: the `icalendar` library's `read_components` reads only one. The user is told, so nothing is silent, but the import of such a file fails, and the reader's code for several is never used. It needs a ticket.
  - Builds on: none.
  - New terms, all code only: `left_out_of_calendar_level` (new term), the names of what the reader left out at the calendar level; `logged_list` (new term), untrusted texts as a Log line lists them; `never_in_event` (new term), the rule of a component that has no place in a `VEVENT`; `CalscaleNotGregorian` and `NotInEvent` (new terms), the two new RFC violations.
  - Layout plan: amended in "By ticket", 242. Switched-off tests: none off or on.
  - Conformance Breaches: ended, "An export of a whole Calendar" (content from outside the Events); none added.
- 2027-01-01: Review of 1c1090b..1b148fd.
  - Fixed: an `X-WR-TIMEZONE` whose zone the times were read in was listed as left out, though the times hold it. It isn't listed any more; one FreeCal can't read, or a second one of another zone, is.
  - Fixed: of two different `VTIMEZONE`s with one unknown `TZID`, only the first can be kept, and the loss of the second was silent. It is now listed as `VTIMEZONE`.
  - Fixed: in a First Sync, a CalDAV resource read again to settle which of two with one UID is kept wrote its Log lines twice (`keep`, `core/src/sync/caldav/incoming.rs`).
  - Fixed: the once-only rule counted a `CALSCALE` over all `VCALENDAR`s of a text, though each may have one.
  - Fixed: for each unknown `TZID` the reader went through all `VTIMEZONE`s again, slow for a text with many.
  - Fixed: the violation's text now says that the `CALSCALE` is left out and the times are read as Gregorian; comments and Property Rule reasons that said too much, and a misleading name in the writer.
  - Declined: matching `CALSCALE` and `VTIMEZONE` by name in the reader, in place of a column of the Property Rules. Con: a further such property needs another match.
  - Declined: one Log line for a file previewed twice. Each preview is a read of the file by the user, as for the violations. Con: choosing another Calendar repeats the line.
  - Declined: leaving a `VTODO` or `VEVENT` inside a `VEVENT` out too. Only `VCALENDAR` and `VTIMEZONE` mean something else in the tree. Con: an invalid component is written back.
  - Declined: one place for the two Log calls of the import and the sync, and for the two that ask `never_in_event`. Con: a third caller may forget one.
  - Decision 4, for review, code left: the builder's con about tasks is larger than said. A resource with only tasks stores nothing, so where the server gives no sync token, every Incoming Sync fetches all of them and writes a `warn` line for each again, against "Once per finding" (ADR 0021). Read from the code, not run. Proposal: no line for a resource that holds no Events, as FreeCal never writes it and so nothing is lost. Strongest con: it departs from "one Log line per text that has any" above, and what such a resource held is then named nowhere. Con of leaving it: the lines push others out of the Log, which is limited in size. The RFC violations of such a resource have the same flaw, at `info`, from before this ticket.
  - Decisions 1 to 3 above stay open. On 2: ADR 0021 wants one report per finding, which speaks for its alternative.
  - No `Stop:` and no `Near miss:`: no later ticket builds on 1 to 4, and each is confined to one place.
  - Rules from changed decisions, where else the calendar level was kept: the reader, the tree, the Event Comparison and the writer follow the new rule. Today's sending of a CalDAV change (`resource_to_send`, `core/src/sync/caldav/resource/mod.rs`) still keeps what is outside the Events byte for byte until 187, so on CalDAV nothing is lost before that.
  - Follow-up tickets: 344 (a text with several `VCALENDAR`s), `needs-triage`; a note in 197 on the drop list's `VCALENDAR` row.
  - New terms. Code only: `UnknownZone` (new term), the `VTIMEZONE`s of one `TZID` FreeCal doesn't know; `Holds::of` (new term), what a CalDAV resource holds, without writing to the Log; and, missing from the list above, `calendar_level_only`, `log_left_out_of_calendar_level`, `left_out_of_calendar_level_line` and `LOGGED_NAMES` (new terms), the Property Rule of those two components, the Log line, its text and its limit of names. Glossary: **Calendar level** (new term), what a `VCALENDAR` holds outside its Events; the ADRs and tickets use it, but `GLOSSARY.md` lacks it.
  - Switched-off tests: none off or on.
  - Conformance Breaches: ended, besides "An export of a whole Calendar": a task or other component beside the Events of a CalDAV resource (RFC 4791) and a `CALSCALE` other than `GREGORIAN` are no longer written from the tree; neither was listed. None added.
- 2027-01-01, the user, on decision 4: agreed, no Log line for a resource without Events. On decision 2: the RFC violation alone, its alternative. Both are the two open boxes. Decisions 1 and 3: approved, with the code-only terms.
- 2027-01-01, the user, on the glossary term: **iCal calendar level**; now in `GLOSSARY.md`.
- 2027-01-01: Started from commit d7889dd.
- 2027-01-01 (the two open boxes, built by `/implement-ticket` in a `/run-part` run, the user not in the loop):
  - Built: a `CALSCALE` other than `GREGORIAN` is reported as the RFC violation alone (`read_roots`, `core/src/ical/read/mod.rs`). Of a CalDAV resource without Events the Incoming Sync writes neither Log line (`read_caldav_resource`, `core/src/sync/caldav/mod.rs`). A test syncs such a resource three times from Radicale, the last two without a sync token, and checks that it is fetched again and never named in the Log. What a resource with Events writes is otherwise unchanged, and so is the import: a file with only tasks still writes its lines, as the user reads it once.
  - Rules from changed decisions: the Log lines of what the reader reports are written in two places only. The Incoming Sync follows the new rule; the import's preview keeps its lines, as the box names CalDAV resources. ADR 0017 ("What the reader can't represent exactly") says both new rules.
  - Decision 5, for review: a resource that held Events and now holds only tasks writes no line either. Alternative: a line when it stops holding Events. Con: that its Events left the Calendar is seen only in the Calendar History.
  - Builds on: none.
  - New terms: none. Switched-off tests: none off or on. Layout plan: no change.
  - Conformance Breaches: none.
- 2027-01-01: Review of d7889dd..f1264c4, the two reopened boxes. Both hold; the new test fails with the lines written as before.
  - Decision 5, for review, confirmed, code left: no loss is untold. To FreeCal a resource that now holds only tasks is a removed one (`keep_and_take_in`, `core/src/sync/caldav/incoming.rs`): its Events leave the window and the Incoming Sync's Snapshot in the Calendar History has the deletion, as when another client deletes an Event, which writes no Log line either. Where the user had an Unsent Change to one, it is a Server Event Replacement, which ticket 332 shows with a toast and a mark; until then it is silent, as for every such deletion. A `VEVENT` that doesn't read is no such case: the resource then counts as unreadable, keeps its Events and has its own Log line. The tasks are safe from a send: a change goes out on the old ETag and is refused, and a later create must find its address empty. Strongest con: that the resource is still there, holding tasks, is said nowhere.
  - Fixed: ADR 0021's exception for the calendar level didn't know of resources without Events; it names them now, as ADR 0017 does.
  - Fixed: ADR 0017's new sentence stood before an older sentence's date, and its "neither" named nothing near it.
  - Fixed: the comment on what the names leave out (`ReadFile::left_out_of_calendar_level`) lacked what has a name that isn't one; the reader's module comment said that every name comes back.
  - Fixed: the comment that FreeCal never writes a resource without Events now says why (no row in the CalDAV table); the test checks that the tasks themselves are fetched again, not only that something is.
  - Declined: asking "no Events" in one place only, as `read_caldav_resource` and `Holds::of` both do. They agree, and the first needs the reports before the second takes the text's content. Con: a change to one can miss the other.
  - Declined: a line for a `VEVENT` inside another component or under a misspelt name, which reads as no Events. No client is known to write one. Con: that resource is now silent.
  - "What it reports" and the second box above say "one Log line per text"; decision 4 replaces that for a CalDAV resource without Events.
  - Rules from changed decisions: the three callers of the reader are the import's preview, which keeps its lines; the Incoming Sync, First Sync included, which follows the new rule; and the writer's reading back, which logs nothing. Ticket 197 would have brought the violations of such a resource back, and reported a `CALSCALE` twice: a note there.
  - No `Stop:` and no `Near miss:`: no later ticket builds on decision 5.
  - Follow-up tickets: none. New terms: none. Switched-off tests: none off or on. Layout plan: no change.
  - Conformance Breaches: none.
- 2027-01-01, the user, on decision 5: agreed, no Log line.
