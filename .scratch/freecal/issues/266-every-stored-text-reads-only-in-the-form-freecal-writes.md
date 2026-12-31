# 266: Every stored text reads only in the form FreeCal writes it

**What to build:** from the discussion of the third P2 `/simplify` (on `2c8fc00..b7ee055`), with the user on 2026-12-09. Most of the Local Store's readers take a text FreeCal never writes, as long as its meaning is clear. `ExcludedDates::read` (`core/src/event/excluded_dates.rs`) takes repeats, any order, spaces, empty entries and `2026-10-12T9:0:0`. The times reader (`EventTimes::read`, `core/src/event/times.rs`) takes `9:0:0` too. Only `RecurrenceId::read` takes nothing but its one form: it writes the value back and compares it with the stored text. Nothing compares a stored text today, but a writer bug that wrote a second spelling would go unseen, and as soon as some code compares a column's text (an SQL check of whether a version changed, say), it would make changes that aren't there.

- The rule (`CODING_STANDARDS.md`, "Conformance", written down on 2026-12-09): a stored text reads only in the form FreeCal writes it. Each reader writes the value it read back with the Local Store's writer, and compares with the stored text. Anything else doesn't read, which is a Local Store Malfunction (ADR 0021, case 1), as an unreadable value is today. The Store Check finds them by the same readers.
- In every build, not only in debug builds (`CODING_STANDARDS.md`, "Invariants"): the check is on a value already being read and costs almost nothing, unlike the Store Check, which reads the whole Local Store.
- The readers: the excluded dates; the times (dates, wall times, zone names); the repeat rule (`event/rule.rs`); every one through `read_text` (`core/src/store/sql/mod.rs`): `Provider`, `Colour`, `View`, `Appearance`, `SyncOutcome`, `SendFailure`, the guests' addresses. Those that already only take their one form get the test alone.
- The iCalendar reader stays as it is: a server's or a file's text is read by value, in any form RFC 5545 allows, and stored only through the Local Store's writers.
- The test `reads_back_as_written_sorted_and_each_once` (`event/excluded_dates.rs`) changes: its lenient texts now don't read.

Strongest con, accepted: a text whose meaning is clear but whose spelling FreeCal wouldn't write (a hand-edited database, a later FreeCal that changed a column's form without a migration) stops FreeCal instead of being read. A change of a column's written form always needs a migration.

Spec: "Untrusted content". ADR 0021. Layout: "By phase", P2, 266.

**Blocked by:** none

**Status:** ready-for-agent

**Effort:** S

**Version:** unassigned

- [ ] For each reader, a stored text with the same value in another spelling (a space, a repeat, another order, `9:0:0`, another case) doesn't read and is reported by the Store Check, naming its column (tests written first and failing)
- [ ] An Event row with such a text stops FreeCal when it's read, as an unreadable value does today
- [ ] Every text the Local Store's writers write reads back to the same value and the same text (round-trip tests per reader)

## Comments

- 2026-12-09 (with the user): considered reading leniently, since nothing compares a stored text and a second spelling means the same values; rejected, because a writer bug would go unseen until code compares the text. Considered checking only in debug builds, as the Store Check; rejected, because the check costs almost nothing and a debug-only one would give one stored text two meanings: a Local Store Malfunction in debug builds, a valid value in release builds, where FreeCal would go on and send from it.
