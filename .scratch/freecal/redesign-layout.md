# Layout plan for the sync tickets of FreeCal 0.1

The target modules, types, tables and test seams of `core/` for the sync tickets of `release-0.1.md`: 242, 186, 187, 188, 282, 189, 192, 193, 194, 201, 197 and 218, with 312, 243 and 332 where they change the same tables. It follows 0.1's rules (ADR 0027): **the server's version wins, nothing is merged, no Conflict is recorded, nothing is dropped.** Rewritten on 2026-12-31; delete it once those tickets are built and reviewed.

A target that tickets may amend, not a contract: a ticket that departs from it edits the section here and adds `(changed in ticket NN: <why>)` (`docs/agents/building-tickets.md`, "Departures"). Code is named by module and symbol, relative to `core/src/`; find it with `grep -n` or LSP.

The version before, for the whole redesign to 1.0, with the merge, Conflicts, dropping and Google, is in git: `git show design/before-0.1:.scratch/freecal-v1/redesign-layout.md`. Done tickets and those of later versions cite its sections ("By phase", P0 to P6). It describes the merging design: a ticket of 0.1 takes nothing from it.

## New terms

Approved by the user on 2026-11-28, not in `GLOSSARY.md`.

- **Entry Version Content**: what one Entry Version holds that the comparison reads: the Managed Fields and the Unimplemented Fields, without its row ID, Calendar or Snapshots. Type `EntryVersionContent` (`comparison/`).
- **Event Comparison**: the comparison per Occurrence, three ways and by Field Group, over every single Event of one UID at once, with the outcome for that UID. In 0.1 only syncs call it. Function `compare_event` (`comparison/`).
- **Snapshot Writer**: the handle through which one Database Transaction makes one Snapshot on the user's side; the Snapshot row is written with its first change, never for a step that changes nothing. Type `SnapshotWriter` (`history/`).
- **Incoming Sync Plan**: what one Incoming Sync will write, decided before anything is written: per UID, follow the server, keep the user's, agree, or a Server Event Replacement; the marks to move; and the replaced Event Entries the user had changed. (changed in ticket 189: without the ETags, which belong to CalDAV alone: `sync/caldav/incoming.rs` writes them in the same Database Transaction.) Type `IncomingSyncPlan` (`sync/plan.rs`).
- **Sides** of the comparison, plain names inside `comparison` and `sync/plan.rs`: `Base` (the versions with the server's mark, or the sent ones of an Unconfirmed Sent Change the server took; changed in ticket 349: a lost answer), `Ours` (the current versions on the user's side) and `Theirs` (the fetched versions).

## The target module tree

Only what these tickets make, change or remove.

```
core/src/
  comparison/               compare_event stays; OnConflict goes (330)
  history/                  the Calendar History: the only writer of entry_version, its spans and snapshot
    mod.rs                  SnapshotWriter: no Unsent Changes from 192 on
    incoming.rs             IncomingSyncWriter: the one write of an Incoming Sync Snapshot, with the
                            server's marks it moves (189)
    unsent.rs               the reader of what differs between the two marks (192)
    undo.rs                 without comparing or asking (329), by `undoes` (312)
  ical/
    read/, write/           no calendar level but unknown VTIMEZONEs (242)
    roundtrip.rs            the round-trip check, pure (197)
  store/
    schema.rs               the baseline migration, edited in place until 63
    check.rs                the Store Check
    sql/caldav.rs           was sql/mirror/caldav.rs: the CalDAV table and Ignored Resources, for the Sync
                            Engine only (187, done)
    sql/unguarded.rs        set_sync_token, was set_synced, stores the sync token only (194); finish_account_sync and
                            finish_calendar_sync stay, as they write the Sync Record
  event/                    propagate_to_events went in 282; pair_with_server, ServerPairing went in 187
  sync/
    mod.rs                  one sync activity per Calendar: `SyncActivities` (193); `take_in`: reads the sides, plans,
                            writes, for every Provider and for the read-back of 193 (changed in
                            ticket 189: not in caldav/incoming.rs)
    matching.rs             which Event Entry an incoming Exception is, pure (282)
    plan.rs                 IncomingSyncPlan, pure (189)
    caldav/incoming.rs      fetch, then plan, then write (189); the Full Fetch (194)
    caldav/sender.rs        the Outgoing Sync: writes from Entry Versions (187), from the marks (192),
                            reads back (193), asks the Mass-Change Guard (201)
    caldav/resource/        goes (187)
  mass_change_guard.rs      counts every Outgoing Sync (201)
```

Not in 0.1, so no module, type, column or parameter is prepared for it: the merge, `history/conflict.rs`, `history/drop.rs`, Mark Reconciliation with `last_full_fetch`, "writes refused" with the origin `mark_read_only`, `google/`. The Write Permissions stay as they are (196).

## Interfaces designed twice

### The Incoming Sync: `IncomingSyncPlan`

- **A, plan then write.** Inside the Database Transaction, read the server's marks and the current versions of the fetched UIDs, compute a pure `IncomingSyncPlan` with `compare_event`, then the `IncomingSyncWriter` writes it.
- **B, write per resource.** The writer compares and writes as each fetched resource comes.
- **Chosen: A.** The plan is a seam the tests reach without a server: each outcome is a unit test of `sync/plan.rs`, and the Radicale tests check the wiring only. Strongest con: two shapes for one step.
- **The fetch runs before** the Database Transaction, as today; its outcome (versions, marks, ETags, sync token) is written in the one Database Transaction (ADR 0019, "The invariant").
- **Plan and writer take the caller's Database Transaction,** as the read-back runs them inside the closing one of an Outgoing Sync (193). In 189 they are built that way already.
- **The `IncomingSyncWriter` has no operation that moves marks alone.** The only other move of the server's marks is of what was sent: a function of its own in `history/`, called in the closing Database Transaction of the Outgoing Sync (192; before it, 188's glue per send).

### The outcomes, from `compare_event` to the plan

`compare_event(base, ours, theirs)` answers per UID: `Conflict`, or `Decided` with an outcome per Occurrence; 189 gives an Exception changed differently on both sides an outcome of its own there, `OccurrenceOutcome::Conflict`. 0.1 turns them into the plan by one rule, a function in `sync/plan.rs`:

| Outcome of the comparison | In the plan |
|---|---|
| every Occurrence unchanged | nothing |
| only `Theirs` changed anything in the UID | follow the server |
| only `Ours` | keep the user's; it stays different from the server's mark and is sent |
| both to the same content (`Agreed`) | the server's mark moves to the user's version |
| `Conflict` of the UID (the Recurring Event's own Event Entry, its Excluded Dates included, changed on one side and anything on the other), or `Combined` for the Event that isn't an Exception | a Server Event Replacement of the whole UID |
| `Conflict` or `Combined` for an Exception, the Recurring Event's Event Entry not differing | a Server Event Replacement of that Exception alone |
| a mix over different Exceptions | each by its own row (decided 2027-01-01, ADR 0027) |

- A replacement writes the server's versions of every single Event of the UID, or of the one Exception, ends the User's Versions and sends nothing.
- `Combined` is read as "replace", so `comparison/` keeps its result although 0.1 never writes it. Strongest con: code whose result is thrown away; kept, as the merge of 0.3 needs it and ticket 330 decides that `compare_event` stays.
- The plan names the Event Entries **the user had changed** among the replaced ones: those whose `Ours` differs from `Base`, a deletion included. 332 records them.

## Tables (end state)

All in `store/schema.rs`, in its one baseline migration, which each ticket edits in place until 63 (ADR 0008). No code converts old rows; a development Local Store from before a change is deleted. Each constraint has a comment naming its rule (changed in ticket 243: the `CHECK`s on flags and on `account.provider` share one, before the baseline migration, as their rule is one); the Store Check holds the rest (ADR 0023, "Where the invariants are recorded"). Every table is `STRICT` (`CODING_STANDARDS.md`, "Conformance"). Tables no ticket here changes aren't listed.

| Table | Change | Ticket |
|---|---|---|
| `account`, `calendar`, `app_state` | `STRICT`, with `CHECK`s on the flags and on `account.provider` | 243 |
| `calendar` | `synced`, the First Sync flag, goes. No sync token means that the ETags of the whole listing are compared, in a First Sync with none, so that it is a Full Fetch; "Not loaded yet" is read from the Sync Record (`last_synced_at` empty) | 194 |
| `snapshot` | origin `redo`; `undoes` is `UNIQUE`, `ON DELETE SET NULL`, on an Undo or a redo only, and a trigger refuses one made without it (changed in ticket 312: the `CHECK` has to allow an emptied one); `undo_over_later_change` goes | 312 |
| `entry_version` | `unimplemented`: the Unimplemented Fields in their canonical form | 186 |
| `event_entry` | `server_version`, the server's Current-Version Mark: (`id`, `server_version`) → `entry_version` (`event_entry`, `id`), `DEFERRABLE INITIALLY DEFERRED`, so that it names only a version of its own Event. The trigger `event_entry_never_changes` allows an update of this column alone | 188 |
| `caldav_server_object` | the text (`data`) goes; Calendar, UID, href and ETag stay | 187 |
| | the round-trip mark, beside the ETag and written with it | 197 |
| `caldav_ignored_resource` | the triggers say "kept", not "mirrored" | 187 |
| `unsent_change` | goes | 192 |
| a table for why a send failed | by Calendar and UID, named `send_failure` after the existing type `SendFailure`; a row goes when its UID no longer differs, or a send of it succeeds (changed in ticket 192: a change made while the send ran still differs, but the last try didn't fail) | 192 |
| `unconfirmed_sent_change` | one row per Event Entry being sent, naming the Entry Version sent, empty for a deletion; normally empty (changed in ticket 349: the table is new, and while it has rows of a Calendar, its Incoming Sync goes before its Outgoing Sync too) | 349 |
| `differing_event_entry`, a view | the Event Entries that differ between the marks, compared by content (changed in ticket 192: every reader and the Store Check ask the schema's one definition; changed in ticket 18: what the user sees as unsent asks `unsent_event_entry`) | 192 |
| `unsent_event_entry`, a view | the Unsent Changes as the user sees them: what differs between the marks, and what differs from the version an Unconfirmed Sent Change names (added in ticket 18) | 18 |
| `equal_entry_version`, a view | the pairs of Entry Versions with equal content, the one comparison of the two views above (added in ticket 18) | 18 |
| `server_event_replacement` | Snapshot and Event Entry, one row for each Event Entry whose change by the user was replaced; goes with its Snapshot | 332 |

**The Current-Version Marks:** the user's is the open Version Span, the server's is `event_entry.server_version`. The ETag is in `caldav_server_object`, by Calendar and UID, written in the same Database Transaction as the mark (ADR 0023, "Who may write").

## Seams for `/tdd`

1. **Pure, unit tests in the module:** `ical/` (242, 197), `sync/matching.rs` (282), `sync/plan.rs` (189), `mass_change_guard.rs` (201).
2. **The core interface** (`Core`, through the `Harness` in `core/tests/support/`): every behaviour the user sees. The Harness runs the Store Check when it is dropped, so every scenario checks the invariants.
3. **The core interface against a server:** `core/tests/support/radicale.rs` (`Radicale`, `RewritingProxy`), for sync wiring, ETags, refusals and rewritten answers (187 to 201).
4. **The window:** `src/test/fakeCore` and the App tests.

**The regression net:** these files of `core/tests/` stay green with at most mechanical changes: `caldav_accounts`, `caldav_discovery`, `caldav_calendars`, `clock`, `settings`, `sidebar_state`, `view_state`, `local_account`, `local_store`, `local_calendars`, `event_times`, `import`, `events`, `sync_timing`. A ticket that has to change one beyond that has departed from this plan and says why. (194 lets adding a Calendar return before its First Sync; a test here that relied on the wait is changed there.) (changed in ticket 243: `settings`, `sidebar_state` and `local_store` each lost a test of a damaged value, which the schema now refuses.)

## By ticket

In working order (`release-0.1.md`). Only what the ticket itself doesn't say about the code.

- **312.** After 329, which leaves `history/undo.rs` without comparison or answers.
- **243.** `store/schema.rs` alone; `stored` (`store/sql/mod.rs`) reads the values as before.
- **242.** `ical/read/mod.rs` and `ical/write/mod.rs`; `calendar_level_holders` and `calendar_level` go. (changed in ticket 242: also `ical/mod.rs`, whose Property Rules keep a `VCALENDAR` or `VTIMEZONE` inside a `VEVENT` out of the tree, so that the writer's `LeftOut::Misplaced` holds; and `logged_list` in `logged.rs`, the one way a Log line lists untrusted names.)
- **186.** The tree goes from the reader through `event/` and the `SnapshotWriter`, which stores the whole Entry Version Content. The scope edits (`event/scope.rs`) carry it. The rule which prefixes a Provider holds is one function beside `UnimplementedFields` (`unimplemented.rs`). (changed in ticket 186: what an edit carries, drops or rewrites in the Pinned Zone is a module of its own, `event/carry/`, as single edits and scope edits both use it; `SnapshotWriter::create` asks the prefix rule for every Event new to a Calendar.)
- **187.** `sync/caldav/sender.rs` calls `write_resource` (`ical/write/mod.rs`) and logs what it left out. `mirror` and `read_caldav_resource` (`sync/caldav/mod.rs`) keep no text; Propagate reads the fetched `ImportedEvent`s, until 189. `Core::original_server_data` goes with the window's view of it. (changed in ticket 187: `mirror` is now `keep_object` and `mirror_and_propagate` `keep_and_propagate`, as the Mirror is gone; `pair_with_server` and `ServerPairing` went already, as only the patching writer used them; the table's reader returns where a Server Object is and its ETag (`ResourceVersion`), and `ServerObject`, with the text, is only what a fetch answers (`remote.rs`).)
- **188.** The mark is set by the Incoming Sync's write and by the Sender's success (`sent`, `sync/caldav/sender.rs`), both through `history/`. Both are glue: 189 replaces the first, 192 the second.
- **282.** `sync/matching.rs`, called by today's `keep_and_propagate` first, by the plan from 189 on. (changed in ticket 282: `propagate_to_events` left `event/` already, as it asks the Sync Engine's matching: it is `propagate` in `sync/caldav/incoming.rs`, which 189 replaces. Its parts 189 can use for `Theirs` and `Base`: `contents_of_uid` (`event/mod.rs`), a Server Object's Events as Entry Version Contents, one per Occurrence in the incoming form, and `Store::versions_with_server_mark`.)
- **189.** `keep_and_propagate` (`sync/caldav/incoming.rs`) becomes fetch → plan → write. The First Sync goes the same way with an empty `Base` until 194. (changed in ticket 189: it is now `keep_and_take_in`, which keeps the Server Objects and hands the UIDs fetched or lost to `take_in` in `sync/mod.rs`; that one knows no Provider. The reset of the Unsent Changes, glue until 192, is `reset_unsent_changes` in `store/sql/history.rs`, called by the `IncomingSyncWriter`.)
- **192.** `history/unsent.rs` is the one reader of what differs; the Sender, the Unsent Mark, the quit warning and the check of a Server read-only Calendar all use it (changed in ticket 192: the count in a Calendar's Sync Status, which the quit warning asks for, is read with the Calendars in `store/sql/mod.rs`, and the Incoming Sync's check for a Signal, the Send Failures' writes and the Store Check ask the same view, `differing_event_entry`; changed in ticket 18: the count, the Unsent Mark and the quit warning ask `unsent_event_entry`). The Sender's `sending`, `sent` and `not_sent` go with the Sent Event Rows and `add_unsent_change`.
- **193.** The lock per Calendar is `SyncActivities` (`sync/mod.rs`); `Core::sync_calendars` begins the Calendar's `SyncActivity`, held until its Sync Record is written (changed in ticket 201: begun in `Core::sync_calendar` before; a second "Send" that waited has to read that the Calendar is no longer paused), and `sync_both_ways` reads its sync state within it (changed in ticket 193: not begun in `sync_calendar` of `sync/mod.rs`, as the check for Unsent Changes before the sync belongs within it too). The closing Database Transaction runs through the `Recorder`, as an Incoming Sync's does, and the read-back through `Remote::fetch` and `keep_and_take_in` (`sync/caldav/incoming.rs`) (changed in ticket 193: with the ETags, Ignored Resources and Pinned Zones of a fetched resource handled in one place). The read-back calls 189's plan and writer with the sent versions as `Base`, after the marks have moved to them. The server's version wins there too: an edit made during the send is replaced where the server rewrote the Event.
- **194.** `first_sync` goes; a First Sync is a Full Fetch. No time of the last Full Fetch is stored (195). (changed in ticket 194: whether a Calendar has finished a sync is `has_synced`, in its Sync Status and in `CalendarToSync`, read from `last_synced_at`; the Snapshot origin for a First Sync goes too, as it is an Incoming Sync's; `SyncScheduler::ask_calendar` also asks for the syncs of added Calendars, with who started them.; `set_synced` is renamed `set_sync_token`, as it stores nothing else; `Remote::changes` asks `still_wanted` before each page, so that removing a Calendar stops its First Sync; without a sync token, `Client::changes` compares the ETags of the whole listing, a Full Fetch where FreeCal holds none; a listing that isn't whole fails the sync; a resource without Events is an Ignored Resource, so `caldav_ignored_resource` has a row for it)
- **201** with **203.** The guard is asked in `sync/caldav/sender.rs` after reading what differs, before the first request. It reads the origins `import` and, from 11 on, `restore` through `history/`. The window's "Send" is in the dialog the pause mark opens, as Paused is a Sync Status of its own (decided 2027-01-01), through the Window Dialogs (`src/lib/windowDialogs.svelte.ts`). (changed in ticket 201: `check` in `mass_change_guard.rs` asks `changes_to_server` of `history/unsent.rs`, whose count is one query in `store/sql/mod.rs`, in one hold of the Local Store with reading what to send; it runs again after the Incoming Sync, whose Server Event Replacements may end the pause. What a sync was started for is `SyncStart` in `sync/mod.rs`, with the user's "Send" (`Core::send_paused`) in it. Paused is a Sync Outcome, so the Sync Record keeps it with its numbers. Changed in its review: the Sync Outcome Sync Error carries what is held back too, counted anew as a failed sync of a Calendar ends, in `RunningSync::end` of `sync_status.rs`. Changed once more in ticket 201, after the user's decisions: "Send" carries the numbers the user was shown, in `SyncStart`'s `approved`, and `check` holds back what is more than them; `Core::send_paused` returns what its own sync held back. `ServerChanges` is `ChangesToServer`. The count reads an origin only for what would change on the server, not for what would be deleted, which 11 adds for the restore.)
- **197.** `ical/roundtrip.rs` is called where a fetched resource is read (`sync/caldav/mod.rs`); the mark is written with the ETag. `server_texts.rs` runs through it.
- **218.** One function drops `ical:X-ALT-DESC` where a user's edit changes the description, called by every scope edit; Undo and syncs don't call it. After 187, which deletes the patching writer that did it. (changed in ticket 218: no function of its own; every scope edit already goes through `EntryVersionContent::edited` in `event/carry/`, which drops what `belongs_to` a changed Managed Field, and that now includes a property the Property Rules mark `KeptWith` one.)
- **332.** The `IncomingSyncWriter` writes `server_event_replacement` from the plan, so the read-back of 193 is covered as well.
