# 242: The calendar level of a text isn't kept in the Unimplemented Fields

**What to build:** ADR 0017, as amended on 2026-12-02 ("What is in the tree", "What the reader can't represent exactly"). Since ticket 216, the iCalendar reader keeps what a text holds at the calendar level as an `ical:VCALENDAR` entry in the Unimplemented Fields of the text's single Event or Recurring Event, or of its earliest Exception. That covers properties such as `X-WR-CALNAME` and components such as a `VTODO`. The writer writes the entry back outside the `VEVENT`s. Nothing at the calendar level is kept any more, except a `VTIMEZONE` whose `TZID` FreeCal doesn't know, which stays an `ical:VTIMEZONE` entry on each Event using it.

- **The reader** (`read_roots`, `core/src/ical/read/mod.rs`) leaves out every calendar-level property and every component other than `VEVENT` and `VTIMEZONE`, whatever the number of UIDs. `calendar_level_holders` goes. The module comment says the new rule.
- **What it reports:** the reader returns the names of what it left out at the calendar level, without values. It leaves out of that list what the writer sets fresh (`VERSION`, `PRODID`, known `VTIMEZONE`s), `METHOD` and `CALSCALE:GREGORIAN`. The import and the Incoming Sync write one Log line per text that has any, at `warn` (ADR 0021: a value left out), built by a function of its own beside `log_violations` that a test checks (ADR 0021, "Tested"). Only a Log line, by decision (ADR 0017, Consequences). A `CALSCALE` other than `GREGORIAN` is an `RfcViolation`, as RFC 5545 defines no other.
- **The Property Rules** (`PROPERTIES`, `core/src/ical/mod.rs`): the `VCALENDAR` row drops the calendar level always. Its reason says why: it describes the calendar the text came from, not its Events. Calendar-level rows stay only where another reader still asks for them, such as the round-trip comparison's list of what the writer sets fresh. `CALENDAR_LEVEL` keeps only `VTIMEZONE` or goes, whichever reads more plainly.
- **The writer** (`write_resource`, `core/src/ical/write/mod.rs`) writes the calendar level from `VERSION`, `PRODID` and the `VTIMEZONE`s alone. `calendar_level` goes. An `ical:VCALENDAR` entry in a tree is `LeftOut::Misplaced`, as the reader never puts one there.
- **Tests:** the reader's tests of where the calendar level sits (`core/src/ical/read/tests.rs`, from `calendar_level` on) become tests that it is left out and reported. The writer's test of a calendar level on another Event becomes one of a misplaced `ical:VCALENDAR` entry. The comparison's test that names `ical:VCALENDAR` (`core/src/comparison/tests.rs`) loses that row. The round-trip check of the servers' texts (`server_texts.rs`) still finds nothing lost.

Spec: "Untrusted content"; "Import/export". ADR 0017; ADR 0021 (case 3, and the exception ADR 0017 names). Layout: "By phase", P2, 242.

**Blocked by:** none

**Status:** ready-for-agent

**Effort:** S

**Version:** 0.1

- [ ] The reader keeps nothing of the calendar level but the `VTIMEZONE`s of unknown `TZID`s, for one UID and for several
- [ ] What it left out is returned by name; the import and the Incoming Sync write one Log line per text, through a tested function; nothing the writer sets fresh, no `METHOD` and no `CALSCALE:GREGORIAN` is in it
- [ ] A `CALSCALE` other than `GREGORIAN` is reported as an RFC violation
- [ ] The writer writes no calendar level from the tree; an `ical:VCALENDAR` entry is `LeftOut::Misplaced`
- [ ] `calendar_level_holders` and the writer's `calendar_level` are gone; the Property Rules say the new rule
- [ ] The round-trip check passes on every text in `server_texts.rs`; every test that passed before passes or is rewritten to the new rule

## Comments

- 2026-12-02 (with the user): written `ready-for-agent`, run before 186, so that the tree is never stored with calendar-level entries and 186 needs no rule leaving them out of a new Exception. Strongest con, accepted: a calendar-level property another client wrote into a CalDAV resource is lost on FreeCal's next write of it, with only a Log line. No server text FreeCal is tested with holds one.
