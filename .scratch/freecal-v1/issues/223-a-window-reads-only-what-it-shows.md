# 223: A window reads only the Event Versions it shows

**What to build:** Reading a window's Occurrences (`shown_events_sql`, `core/src/store/sql/mod.rs`) reads every current Event Version of the shown Calendars through the partial index on Calendar and start (178), as it read every Event Row before 178: the cost grows with the Calendars' size, not with what the window shows. Noted from the review of 178 on 2026-11-29, to take up when a real Calendar feels slow; a measurement decides between the options.

Why splitting the query into all-day and timed Events doesn't help: a search on the start can bound it only from above (it starts before the window's end), never from below, as an Event that started long ago may still run into the window. Each query would still read nearly every past Event.

Options:

- **A lower bound from the longest single Event:** search "starts after the window's start minus the Calendar's longest duration", kept per Calendar on every write. Strongest con: one very long Event makes the bound useless for its Calendar, and Recurring Events, whose end is the series', need a path of their own.
- **An R\*Tree interval index** (SQLite's extension) on start and end of the current Event Versions, kept by triggers. Strongest con: the build must enable the module, and it is a second structure that must never drift from `event_version`.

Spec: "Local Store". Layout: "By phase", 178.

**Blocked by:** none

**Status:** needs-triage

**Effort:** M

- [ ] A measurement on a large Calendar shows the window's read is worth changing, and names the option chosen
- [ ] A query-plan test shows a window reads only the Event Versions that can overlap it
