# 224: Panics and the shell's failures reach the Log

**What to build:** The shell follows ADR 0021 ("No failure is silent"). Ticket of 2026-11-29, from writing the ADR.

- **Panics:** a panic hook installed with the Log writes the panic's message and location at `error` before the default hook runs, from the core's threads and the shell's alike. A panic in the core today reaches stderr only, which a desktop user never sees.
- **The shell's discards:** each `.ok()`, `unwrap_or…`, `find_map`/`filter` and `Err(_) =>` in `src-tauri/src/` (`autostart.rs`, `desktop_watch.rs`, `handoff.rs`, `main.rs`; `grep -nE "\.ok\(\)|unwrap_or|Err\(_\)"`) is either no failure by the ADR (an attempt with another answer taken; a comment says so where it isn't plain) or reported by the ADR's order: failing, returning, or a Log line.

Spec: "Untrusted content". ADR 0021. `CODING_STANDARDS.md`, "Failures".

**Blocked by:** none

**Status:** ready-for-agent

**Effort:** S

- [ ] A panic on any thread writes one `error` line to the Log; a test drives the hook's line-building function
- [ ] Every discard in `src-tauri/src/` is no failure or reported; the ticket comment lists each with how
- [ ] No Log line holds Event content

## Comments
