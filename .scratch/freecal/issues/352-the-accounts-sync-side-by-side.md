# 352: The Accounts sync side by side

**What to build:** All syncs the Sync Scheduler asks for run one Account after another on one thread. A long sync of one Calendar, as its First Sync, or a server that answers slowly (up to 60 seconds for each request), so holds up the syncs of every other Account: their Polls, the sending after an edit, and the attempt to send before FreeCal quits, which gives up after 5 seconds and then says that changes are unsent though their server could be reached. Each server Account gets its syncs on a thread of its own; the Calendars of one Account still sync in order. `Core::send_before_quit` waits for the syncs it asked for, whichever thread runs them.

Spec: "Sync engine"; "Quitting". ADR 0019.

**Blocked by:** 194

**Status:** needs-triage

**Effort:** M

**Version:** 0.4

- [ ] While a sync of one Account waits for its server, an edit in another Account's Calendar is sent (test with a held request)
- [ ] The same when FreeCal quits: it returns once the other Account's changes are sent
- [ ] Two Accounts' syncs at once leave the Sync Statuses and the Calendar History as one after another would; the Store Check passes
- [ ] `GLOSSARY.md`'s Sync Scheduler says how the syncs run

## Comments

- 2027-01-01: From the review of 193, decision 1. Strongest con: several syncs at once, which the Sync Status, the Signals and the tests have met only while a Calendar was being added, until ticket 194, for a wait that is short but for First Syncs and slow servers. Within one Account the wait stays.
- 2027-01-01, the user: into 0.4.
- 2027-01-02, with the user (architecture review before part C): this ticket rewrites how `Core` runs the syncs (`sync_account_calendars`, `sync_calendars`, `run_syncs`, `send_before_quit`, `core/src/lib.rs`). Decide first whether that becomes a module of its own behind the core interface. Not worth it before, as it would need nearly all that `Core` holds and hide little; the threads may change that.
