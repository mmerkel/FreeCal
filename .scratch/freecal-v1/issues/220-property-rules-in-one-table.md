# 220: The rules per property name in one table

**What to build:** What FreeCal does with a property of a given name is decided in several places that must agree: the reader (`DROPPED`, `core/src/ical/read/mod.rs:50`; `VERSION`/`PRODID` in `read_roots`, :282; `ical::TIME_PARAMETERS`), the writer (`VERSION`/`PRODID`, `core/src/ical/write/mod.rs:92`; `DTSTAMP`/`LAST-MODIFIED`/`DURATION`, :335; the managed properties) and the Event Comparison (`entry_group`, `core/src/comparison/mod.rs:528`). And the writer guesses by its own checks whether the reader would read an entry of the Unimplemented Fields as a managed field (`read_as_managed`, `ical/write/mod.rs:341`, with `is_time`, :599, which unlike the reader neither trims nor reads `TZID`); a wrong guess changes the Event on the round trip silently. Found by `/simplify` over 174 to 177; decided with the user on 2026-11-28.

- **The table:** `PROPERTIES` in `ical/mod.rs`, one **Property Rule** (`PropertyRule`) per property name: the **Managed Field** (`ManagedField`) it is read into, if any; whether the writer sets it; whether RFC 5545 allows it once in a `VEVENT` (216 fills this column); whether it is dropped and why. `DROPPED` becomes the rows with a reason. A Rust constant, not the Local Store.
- **Users:** the reader, the writer and `entry_group` read the table; `entry_group` maps a Managed Field to its Field Group, so the Field Group stays the comparison's.
- **The reader's predicates:** for each managed property whose reading depends on its value (`EXDATE`, `RRULE`, `RECURRENCE-ID`), the reader exports one function "would this property read as the managed field", and the writer calls it in place of its own checks; `is_time` goes. The writer calls the reader's `RRULE` check already (`rule::imported`).

Spec: "Untrusted content". ADRs 0017 ("What the reader can't represent exactly"). Layout: "By phase", P1, 220; 216.

**Blocked by:** none

**Status:** done

**Effort:** M

- [x] One `PROPERTIES` table; the reader, the writer and `entry_group` read it, and no other code in `ical/` or `comparison/` matches on a property name for these rules
- [x] `DROPPED` lists exactly the table's dropped rows; its test still holds
- [x] The writer asks the reader whether an `EXDATE`, `RRULE` or `RECURRENCE-ID` entry reads as managed; a test writes an `EXDATE` with spaces and with a `TZID` FreeCal doesn't know and finds the reader's answer
- [x] 175's and 176's tests pass unchanged

## Comments

- 2026-11-28: From the grilling on `/simplify`'s skipped items, Q2 and Q3 (with Q8). Runs before 178, well before 216, whose once-only and `METHOD` rules become columns here. New terms approved: **Property Rule**, **Managed Field**. Strongest con: one more ticket ahead of 180.
- 2026-11-29: Started from commit b9901df.
- 2026-11-29 (implementation): **Decision, for review:** `RECURRENCE-ID` gets no reader predicate. Since 215 the reader takes the first `RECURRENCE-ID` whatever it holds and refuses the text when it doesn't read, so its reading no longer depends on its value; the writer leaves out a tree `RECURRENCE-ID` on an Event that isn't an Exception, as before, now matched on `ManagedField::RecurrenceId` rather than the name. Strongest con: the writer still mirrors the reader's order of reading (`RRULE` only without a recurrence ID, `EXDATE` only after a rule read, the first `RECURRENCE-ID` always), so a change there needs both sides.
  - Built: `PROPERTIES` in `core/src/ical/mod.rs`, one Property Rule per path in `DROPPED`'s form; the reader reads it for the calendar level it leaves out (`VERSION`, `PRODID`, `CALSCALE:GREGORIAN`, `VTIMEZONE`), the parameters of a managed property it drops (the time parameters, all of `DURATION`'s) and the properties it drops (`DTSTAMP`, `LAST-MODIFIED`, `DURATION`); the writer reads `set_by_writer` for the tree's entries and the parameters of a time; `entry_group` maps a rule's Managed Field to its Field Group. `TIME_PARAMETERS`, `forget_parameters`, `drop_all` and `is_time` are gone.
  - The new test writes `EXDATE`s with trailing spaces and with `TZID=Custom`: the trailing spaces were the silent case (chrono skips leading spaces but refuses trailing ones, the reader trims both).
  - Names (new terms, for approval): `Field` (`Read`, `KeptWith`, `Unmanaged`), what a Property Rule says of a Managed Field; `Dropped`, what the reader leaves out and why; `CALENDAR_LEVEL`, the tree's entries the writer writes outside the `VEVENT`.
  - Departures: recorded under 220 in the layout plan.
  - Conformance Breaches: none.
