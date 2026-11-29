# 225: Reading and writing iCalendar report every failure

**What to build:** The code that reads, writes and compares Event content follows ADR 0021 ("No failure is silent"): `core/src/ical/`, `core/src/event/`, `core/src/comparison/`, `core/src/history/`, `core/src/structured_text.rs`, `core/src/unimplemented.rs`. Ticket of 2026-11-29, from writing the ADR, after 219 and 220 each found a value left out silently.

- Each `.ok()`, `unwrap_or…`, `filter_map`, `let … else { return/continue }` and `Err(_) =>` is either no failure (an attempt with another answer taken, such as a time zone name tried before an offset) or reported by the ADR's order: failing the action where Event content would be lost, else returned to the caller (`DROPPED`, an RFC violation, `LeftOut`, a `Result`), else a Log line.
- `log_violations` (`ical/read/mod.rs`) stays `info`: the Log keeps it since ADR 0021.
- Runs before 186 and 187, which build on the reader and the writer.

Spec: "Untrusted content". ADRs 0017, 0021. `CODING_STANDARDS.md`, "Failures".

**Blocked by:** none

**Status:** ready-for-agent

**Effort:** M

- [ ] Every discard in the files above is no failure or reported; the ticket comment lists each with how, grouped by file
- [ ] Each failure that is newly failed or returned has a test that meets it
- [ ] Each new Log line holding untrusted text is built by a function a test checks

## Comments
