# 228: A repeating failure is logged once

**What to build:** ADR 0021, "Once per finding": a failure that repeats is logged when it begins and when its cause changes, not at every try. Today the scheduled sync writes `Syncing Account … failed` at every try (`Core::run_scheduled_syncs`, `core/src/lib.rs`), so an Account that fails for a day fills the Log, which starts again empty at its size limit and loses the lines before. Ticket of 2026-11-29, from writing the ADR.

- The Log line is written where a Sync Error begins or changes its kind in the Sync Status (190 settles the Sync Status, 193 the sync activity per Calendar), not where a try fails.
- Every other Log line in the core that a sync can write again for the same thing (`grep -rn "log::" core/src`) follows the same rule, or is recorded once as an Ignored Resource is.

Spec: "Sync". ADR 0021.

**Blocked by:** 190, 193

**Status:** ready-for-agent

**Effort:** S

**Version:** unassigned

- [ ] A test syncs a failing Account three times and finds one Log line, then a second when the cause changes
- [ ] The ticket comment lists each Log line a sync can write again, with how it now follows the rule

## Comments
