# 194: A server Calendar is stored empty when added; its First Sync is a Full Fetch

**What to build:** The First Sync as ADR 0023 decides it: adding an Available Calendar stores the Calendar at once, with no Entry Versions, sync token or ETags, and its First Sync is its first Incoming Sync, a Full Fetch (ADR 0019) that takes in everything as one Incoming Sync Snapshot in one Database Transaction. The First Sync's own write, its stored state "First Sync unfinished" and the paged rest of an unfinished one come out. Old ticket 155 (`git show design/snapshot-line:.scratch/freecal-v1/issues/155-first-sync-is-a-full-fetch.md`) as written. The dialog choosing the Calendars (208) isn't in 0.1; today's way of adding them stays.

- **Adding Available Calendars** (`Core::add_calendars`) stores each chosen Calendar, sends "Calendars changed" once and asks the Sync Scheduler for their Incoming Syncs, without waiting for them. The add-Account dialog and "Manage calendars…" (`saveCalendars`, `src/lib/Sidebar.svelte`) return once the Calendars are stored, and they fill in as their First Syncs finish. A First Sync that fails is the Calendar's Sync Error, no longer an error of adding, so `sidebar.addCalendarsFailed` (`src/i18n/en.ts`) speaks of adding only.
- **The Full Fetch** is the Incoming Sync's path when a Calendar has no sync token, its server gives no ETags, or the server resets the sync token: every resource fetched into memory (CalDAV: the member listing and the multiget in pages, `caldav.rs`), then 189's plan and writer, with the CalDAV table's rows, their ETags, the Ignored Resources and the sync token in the same Database Transaction. With no marks, all of it is "only the server changed". Nothing is written page by page; this ends 179's one Snapshot per page and 189's separate First Sync path.
- **Interrupted** by the network or by FreeCal closing, a Full Fetch leaves nothing behind; the next Incoming Sync starts it again.
- **"Not loaded yet" is read, not stored:** the Sync Status reports whether a Calendar has finished a sync; none means its First Sync hasn't. The sidebar's line reads its texts from that: "Loading for the first time…" while it syncs, "Not loaded yet" otherwise, with the state beside it, so that an empty Calendar never looks like one without Events (ADR 0021). 202 later turns them into the marks' tooltips.
- **Editing a Calendar still loading** is allowed; the Full Fetch finds such an Event on the user's side only, and the next Outgoing Sync sends it. **Cancelling** is removing the Calendar (ticket 112's rule for a Calendar removed meanwhile). **An Undo of the First Sync's Snapshot** is no special case.
- **What comes out:** `first_sync` (`sync/caldav/incoming.rs`) and the paged rest; the Calendar's First Sync flag (`calendar.synced`, set by `set_synced` in `unguarded.rs`; the `finish_*_sync` there stay, as they write the Sync Record that "Not loaded yet" is read from), and `first_sync_unfinished` in the Sync Status (`sync_status.rs`, `store/sql/mod.rs`); in the window, "· not fully loaded" (`src/lib/Sidebar.svelte`), as nothing is loaded in part any more, and the Unsent Mark's reason for an unfinished First Sync (`src/lib/unsent.ts`).

Spec: US-5, US-152; "Signals"; "Sync engine"; "Choosing server Calendars". ADRs 0023 ("Calendars", "Consequences"), 0019 ("Whether the server changed"). Layout: "Tables (end state)" (`calendar`); "By ticket", 194.

**Blocked by:** 193

**Status:** done

**Effort:** M

**Version:** 0.1

**Rewritten:** `core/tests/caldav_first_sync.rs`; `sync_status.rs`'s First Sync tests; the three "First Sync is unfinished" tests of `src/App.sync.test.ts`. **Deleted tests:** `caldav_sync.rs`'s `a_calendar_whose_first_sync_didnt_finish_*`; `sync_status.rs`'s `a_calendar_quit_during_its_first_sync_*`; `src/lib/unsent.test.ts`'s "an unfinished First Sync holds the changes back".

- [x] Adding a Calendar stores it at once, empty, and returns without waiting for its First Sync
- [x] Its First Sync is one Incoming Sync Snapshot in one Database Transaction, every version with the server's mark; the Local Store holds no Entry Version of it before (test with a held request)
- [x] A sync-token reset and a server without ETags go through the same Full Fetch
- [x] An interrupted First Sync leaves nothing and runs again from the beginning at the next Incoming Sync
- [x] An Event created in a Calendar still loading is sent after its First Sync
- [x] The core reports whether a Calendar has finished a sync; the TypeScript types are regenerated
- [x] The sidebar says "Loading for the first time…" and "Not loaded yet" from it, after an Account is added and after "Manage calendars…"; a failed First Sync shows as the Calendar's Sync Error (component tests)
- [x] The First Sync flag, `first_sync_unfinished` and the First Sync's own write are gone from the Local Store, the core and the window
- [x] The tests above rewritten or deleted; the Store Check passes after every scenario
- [x] `GLOSSARY.md`'s Sync Status and Available Calendar checked for an unfinished First Sync

## Comments

- 2026-12-31 (session 3 of the 0.1 plan): checked that today's way of adding server Calendars works after this ticket without 208: `Core::add_calendars` has the same callers and only stops waiting. What was missing is written in above: the sidebar's two texts stay, as 202, which was to bring them back, isn't in 0.1.
- 2027-01-01, from the review of 193: with the First Syncs on the Sync Scheduler's one thread, a long one holds up every other Account's syncs, and the attempt to send before quitting, whenever Calendars are added. Until now it did so only where a sync of the same Calendar was asked for meanwhile. Ticket 352 proposes a thread for each Account; this ticket doesn't need it.
- 2027-01-01: Started from commit 68e971c.
- 2027-01-01 (build): Built. Adding server Calendars stores them empty and returns; the Sync Scheduler runs their First Syncs, each an Incoming Sync like any other. A Calendar without a sync token gets a Full Fetch, taken in as one Incoming Sync Snapshot in one Database Transaction.
  - **Decisions, for review**
    1. No sync token always means a Full Fetch, as the ticket and the layout plan say, also on a server that gives ETags but never a sync token. Alternative: compare the ETags of the member listing there and fetch only what differs, as before. Strongest con: each Poll of such a server downloads the whole Calendar.
    2. A First Sync sends nothing; an Event created meanwhile goes with the next sync: the one its change asked for, or the next Poll. Alternatives: send at the end of the First Sync, or ask the Sync Scheduler for another sync after it. Strongest con: where the change's own sync was taken up by the First Sync (a change made Offline, or before the First Sync began), it waits for the next Poll, 5 minutes or 15 in the background, and quitting says it is unsent.
    3. The First Syncs of added Calendars count as started by the user, as until now (`SyncScheduler::ask_calendar` carries who asked). Alternative: as FreeCal's own. Strongest con: a local change's sync in the same Account and batch counts as the user's too, which costs a request for the privileges of a Server read-only Calendar.
    4. The core sends the added Calendars' Sync Statuses right after "Calendars changed". Alternative: the window reads the Sync Statuses again on "Calendars changed". Strongest con: a new row can say "Not loaded yet" for a moment before "Loading for the first time…".
    5. The Snapshot origin for a First Sync (`SnapshotOrigin::FirstSync`) is gone, which the ticket doesn't name: a First Sync's Snapshot has the origin of an Incoming Sync. Alternative: keep it for the Calendar History's text. Strongest con: the Calendar History can't say "first sync" from the origin.
    6. A resource whose ETag FreeCal holds already writes no reader Log lines when a Full Fetch reads it again. Otherwise a server without sync tokens would repeat them at every Poll. Alternative: log each time. Strongest con: one more read of the Known Server Resources in each Incoming Sync, and a resource without an ETag still logs each time.
  - **Builds on:** 193, decision 1 (a sync waits for the one running).
  - **Near misses:** the Sync Record is written after the First Sync's Database Transaction, so FreeCal stopping between the two leaves a loaded Calendar saying "Not loaded yet", until its next sync ends; that one sends nothing either, so its changes go with the one after. Nothing is lost.
  - **New terms (all code only):** `has_synced` (`hasSynced` in the window), whether a Calendar has finished a sync; `calendars_added`, which sends the Sync Statuses of decision 4; `FETCH_PAGE`, the most resources one request of a fetch asks for, was `FIRST_SYNC_PAGE`; in the tests `add_loaded_calendars`, which adds Calendars and runs their First Syncs, `Large`, a Calendar of more than one page, `unchanged`, the Full Fetch or none of a sync that finds nothing new, and `relaunched`.
  - **Layout plan:** "By ticket", 194, amended: where "finished a sync" is read, the origin that goes, and the Sync Scheduler.
  - **Tests:** `core/tests/caldav_first_sync.rs` rewritten, with one test or more for each core box, each with the Store Check after it; the interruption is tested by the server going away during a held request, then a new launch; FreeCal stopping in the middle of a fetch isn't tested on its own, as nothing is written before the one Database Transaction. `sync_status.rs`, `caldav_sync.rs`, `App.sync.test.ts`, `unsent.test.ts` and `Sidebar.accounts.test.ts` rewritten or thinned as the ticket says. Tests that relied on adding to wait now use `add_loaded_calendars`. Also deleted: the tests in `caldav_sync.rs` of two pages of one First Sync meeting. Switched-off tests: none turned off or on.
  - **Glossary:** "Sync Status" and "Available Calendar" checked; neither speaks of an unfinished First Sync, so nothing changed. The note in 297 on the First Sync's pages is corrected.
  - **Follow-up tickets:** none.
  - Conformance Breaches: none
