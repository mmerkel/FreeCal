# 231: An Event's stored times are parsed once, when read

**What to build:** follow-up to 229, decision 1, from its discussion of 2026-11-29. Today the Local Store's Event-row reader (`event_fields`, `core/src/store/sql/mod.rs`) checks that an Event's stored values read (`EventFields::unreadable_field`, `core/src/event/when.rs`) but hands them on as text, which every use parses again. So each value is parsed twice, and what "reads" means is written down twice: a use that learns a new rule without `unreadable_field` would turn a Local Store malfunction into an error returned. This ticket does the times; 232 the rule.

- The reader parses the start, the end and their zones once, into typed values (`StoredWhen`, `core/src/event/when.rs:62`, holds them parsed, not as `String`); a value that doesn't parse stops FreeCal as today (`malfunction`).
- The time checks of `unreadable_field` go: the parse in the reader is the check.
- The code that uses an Event's times takes the typed values and no longer fails on them. `CoreError::UnreadableEventTime` goes, with its `ErrorCode` and the window's message, unless a time FreeCal makes from an edit still needs it; then it stays for that alone and the ticket comment says where (229, decision 3).
- What the writers send and what the Local Store holds is unchanged: a stored time writes back as the same text.
- Runs after 226 and before 179, so the tickets from 179 on build on parsed values.

Spec: "Untrusted content". ADR 0021. `CODING_STANDARDS.md`, "Failures".

**Blocked by:** none

**Status:** ready-for-agent

**Effort:** M

- [ ] The hostile-store tests of 229 for a time or zone (`core/tests/events.rs`, `core/tests/recurrence_scopes.rs`) still find FreeCal stopped, naming the field
- [ ] No use of an Event's stored times returns `UnreadableEventTime` (`grep -rn UnreadableEventTime core/src` finds only what an edit makes, or nothing)
- [ ] A round-trip test finds every time format FreeCal stores (all-day date, wall time with zone) written back as the same text

## Comments
