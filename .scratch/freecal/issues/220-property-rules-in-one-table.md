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
- 2026-11-29: Review of b9901df..5a18244 (ticket 220's commit is de0c432; the later two are ADR 0021's).
  - Fixed: the writer asked the reader about an `EXDATE` or `RRULE` entry as stored, then wrote it without its control characters, so `EXDATE:20261013T090000\u{1}` read back as excluded dates, a silent change. What the writer writes of a property is now one function (`write::as_written`), which the content line and the check both use. Test: `an_entry_of_the_tree_is_reported_where_the_reader_reads_it_as_managed`, with fixed expectations, where before it compared the writer with the same predicate the writer calls; it now covers a spaced `EXDATE`, one in `TZID=Custom`, one with a control character, an unreadable one and an `RRULE` with a control character.
  - Fixed: a component at the calendar level named like a dropped property (`BEGIN:VERSION`, `BEGIN:CALSCALE`) was dropped silently by the property's rule. A Property Rule now says whether it is a component's (`PropertyRule.component`), and the lookups at the calendar level are `of_calendar_property` and `of_calendar_component`. Test: `a_calendar_level_component_named_like_a_dropped_property_is_kept`.
  - Fixed: the writer left out a calendar-level `VTIMEZONE` component by its name; it now reads the `VCALENDAR.VTIMEZONE` rule's `set_by_writer`, and reports it as `SetByWriter` (was `Structure`; a `VEVENT` there stays `Structure`).
  - Fixed: "the reader drops every value" was `dropped.is_some()` in three places, beside `drops(value)`; now one method, `PropertyRule::drops_all`.
  - Fixed: `Field::Unmanaged` and "a name without a rule is unmanaged" read like "unmanaged fields", which `GLOSSARY.md` lists under Avoid. `PropertyRule.field` is an `Option<Field>` now, and the doc says what has no rule goes to the Unimplemented Fields.
  - Fixed: the defaults row `KEPT` (path `""`) is `ROW`, documented as the columns' defaults.
  - Fixed: `CALSCALE`'s reason said the writer sets it; the writer writes no `CALSCALE`. The reason now says a text without `CALSCALE` means the same.
  - Declined: deriving the writer's list of managed properties written (`vevent`, whose parameters entries aren't Misplaced) from the table. The list says what this writer wrote for this Event (`RRULE` only with a rule), not a rule per name. Strongest con: a new managed property has to be added there as well as to `PROPERTIES`.
  - Declined: a helper for `.is_some_and(|rule| rule.set_by_writer)`, used three times. It is a one-line idiom, and a helper would only rename it. Strongest con: if `set_by_writer` gains a condition, three call sites change.
  - Declined: `ManagedField::Uid` maps to the Field Group Unimplemented. It is documented and behaves as before. Strongest con: it reads oddly beside the other Managed Fields.
  - Checked, as intended: the decision that `RECURRENCE-ID` gets no predicate holds in the code (the reader refuses one that doesn't read and otherwise takes the first). `DROPPED` is exactly the dropped rows, in a new order. `entry_group` gives each name the Field Group it gave before.
  - Decisions for review: none new; the `RECURRENCE-ID` decision above stays open.
  - Follow-up tickets: none.
  - New terms (for approval): `Field` (`Read`, `KeptWith`), `Dropped`, `CALENDAR_LEVEL`, as listed above; a rule's **path** (`COMPONENT.PROPERTY[;PARAMETER]`, `VCALENDAR`, `*`); `set_by_writer`; `PropertyRule.component`; `drops_all`; `reads_as_rule` and `reads_as_excluded_dates`, the reader's checks the writer calls; `as_written`, a property as the writer writes it, with what it leaves out.
  - Conformance Breaches: none.
