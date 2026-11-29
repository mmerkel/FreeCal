# 229: A Local Store malfunction stops FreeCal

**What to build:** ADR 0021, case 1, as amended on 2026-11-29: a Local Store malfunction stops FreeCal. Ticket 225 built the rule it replaces, keeping the damage small, so its code that does what it can without the value goes. Ticket of 2026-11-29, from the grilling after the review of 225.

- The shell's panic hook (`log_panics`, `src-tauri/src/main.rs`) ends the process (`std::process::abort`) after its Log line, so every panic stops FreeCal; today a panic ends only its thread. The core's tests keep unwinding.
- Where a stored value doesn't read, the reader panics, with a message naming the Calendar ID, the Event ID and the field, through `logged()`, and no Event content. A value the user or the server gives stays an error returned, as today: only what the Local Store holds panics.
- Ticket 225's code that does what it can without a stored value goes: the rule left out of a resource sent (`rule_to_send`, `core/src/sync/caldav/resource/write.rs`), `LeftOut::UnreadableRule` (`core/src/ical/write/mod.rs`), a rule that doesn't build taken as no rule (`OccurrenceStarts::new` returning `Ok(None)`, `imported`'s `.ok()??`, `core/src/event/rule.rs`), and `CoreError::UnreadableRule` where it stands for a stored rule. `grep -rn "UnreadableRule\|UnreadableTime\|malfunction" core/src` finds the rest.
- SQLite reporting its file damaged (`SQLITE_CORRUPT`, `SQLITE_NOTADB`) stops FreeCal the same way.
- Runs next, before 226.

Spec: "Untrusted content". ADR 0021. `CODING_STANDARDS.md`, "Failures".

**Blocked by:** none

**Status:** ready-for-agent

**Effort:** S

- [ ] A test of the shell finds that a panic ends the process after writing its Log line
- [ ] The hostile-store tests of 225 (`core/tests/recurrence_scopes.rs`, `core/tests/events.rs`, `sync/caldav/resource/tests.rs`, `ical/write/tests.rs`) expect a panic naming the field, and the Local Store unchanged
- [ ] A test finds that a rule the user enters that doesn't build is still an error returned, not a panic
- [ ] The ticket comment lists each path of 225 removed

## Comments
