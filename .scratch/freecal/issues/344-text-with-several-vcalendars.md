# 344: A text with several VCALENDARs is read

**What to build:** RFC 5545 (3.4) allows iCalendar text to hold several `VCALENDAR`s one after the other. FreeCal refuses such a text as "not a calendar", so the import of such a file fails: `icalendar::parser::read_components` (0.17.15) gives an error if anything follows the first component. The reader's code after that step already takes several (`read_roots`, `core/src/ical/read/mod.rs`).

- `read_vcalendars`, where every reader of iCalendar text starts, gives each `VCALENDAR` of the text, in order, also with empty lines between them.
- The Events of all of them are read as those of one file. Each `VCALENDAR` has its own `VTIMEZONE`s and `X-WR-TIMEZONE`.
- A text in which one `VCALENDAR` can't be parsed is refused whole, as today.

Spec: "Import/export"; "Untrusted content". ADRs 0017, 0021.

**Blocked by:** none

**Status:** needs-triage

**Effort:** S

**Version:** unassigned

- [ ] A file with two `VCALENDAR`s, with and without empty lines between them, is imported with the Events of both
- [ ] Two `VCALENDAR`s with different `VTIMEZONE`s of one `TZID` each give their own Events the zone they name
- [ ] A text whose second `VCALENDAR` can't be parsed is refused, and nothing of it is imported
- [ ] Two Events of one UID in different `VCALENDAR`s are treated as two in one `VCALENDAR` are

## Comments

- 2027-01-01: From the review of 242, whose builder found it; it is older than 242. Checked with the library alone: one `VCALENDAR` parses, two or three give an error. The user is told, so nothing is silent, and it is no Conformance Breach, as FreeCal writes no such text. Strongest con of building it: FreeCal must split the text itself or change the parser, for files that few programs write; no server text FreeCal is tested with is one.
