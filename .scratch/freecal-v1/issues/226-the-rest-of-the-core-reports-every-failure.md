# 226: The rest of the core reports every failure

**What to build:** The core's code outside 225 follows ADR 0021 ("No failure is silent"): `core/src/caldav.rs` (the CalDAV client's HTTP and XML), `core/src/store/`, `core/src/sync/` (but `sync/caldav/resource/`, which goes in 187), `core/src/sync_status.rs`, `core/src/sync_scheduler.rs`, `core/src/lib.rs`, `core/src/clock.rs`, `core/src/guests.rs`, `core/src/view.rs`, `core/src/import/`. `core/src/journal/` is left out: it goes in 182. Ticket of 2026-11-29, from writing the ADR.

- Each `.ok()`, `unwrap_or…`, `filter_map`, `let … else { return/continue }` and `Err(_) =>` is either no failure or reported by the ADR's order. Where a server's answer can't be read, the default is a Sync Error or a returned error, not a Log line.
- Logging a repeating failure once is 228, not this ticket.

Spec: "Untrusted content", "Sync". ADR 0021. `CODING_STANDARDS.md`, "Failures".

**Blocked by:** none

**Status:** ready-for-agent

**Effort:** M

- [ ] Every discard in the files above is no failure or reported; the ticket comment lists each with how, grouped by file
- [ ] Each failure that is newly failed or returned has a test that meets it
- [ ] Each new Log line holding untrusted text is built by a function a test checks

## Comments
