# 182: The Change Journal goes

**What to build:** The last part of old ticket 147 (`git show design/snapshot-line:.scratch/freecal-v1/issues/147-undo-and-redo-are-snapshots.md`): with Undo a Snapshot (180, 181), the Change Journal and everything built on it come out of the core, the core interface and the window. Mostly deletions. Between this ticket and 183 the window has no undo, and between this ticket and 184 no Event's History (decision 1 of the redesign plan).

- **The core:** `journal/` whole (`mod.rs`, `undo.rs`, `list.rs`); `journal_transaction`, `journal_event_modification` and their SQL in `store/sql/journal.rs`; the hash of an Event Version; undo per Event; the listings and `event_history`; the Dangerous Undo; the 90-day removal of Journal Transactions (dropping Snapshots is 185); 178's carried ID column. The running of a set of writes as one step belongs to `history/`: one such step is one Snapshot through the `SnapshotWriter`. The Snapshot's origin type replaces `TransactionOrigin`. `mass_change_guard::exceeded` stays, unused, for 201.
- **Unsent Changes until 192:** the `SnapshotWriter` adds the Combined Event Key of each Event Version begun or ended by a Snapshot whose origin isn't an Incoming Sync to `unsent_change`, as `record_journal_event_modification` did. The Sent Event Rows' hooks (`sending`, `sent`, `not_sent`) move to `sync/caldav/sender.rs` and compare the Event Versions' row IDs in place of the hash, since a row never changes. Moved, not rewritten; 192 deletes both with the table.
- **The core interface:** `undo` with its targets, `change_journal`, `journal_transaction_events`, `event_history`, `undo_history`, and the Journal Transaction in the result of every change (`Changed<T>`); their commands in `src-tauri/src/main.rs`. The generated types are rewritten.
- **The window:** the Change Journal's dialog (today's code calls it "Undo History"; the name now belongs to what Ctrl+Z steps through, so nothing takes it back for a dialog) and its menu entry; the History button in an Event's details; the Undo button on toasts. Ctrl+Z and redo do nothing until 183. Only what the type change forces.
- **Docs:** `GLOSSARY.md` loses Change Journal, Journal Transaction, Journal Event Modification, Record a Journal Event Modification, Transaction Origin (a Snapshot's origin) and Dangerous Undo; Database Transaction and Incoming Sync lose the Journal Transaction; First Sync loses "the Change Journal doesn't record it". `CODING_STANDARDS.md` follows where it names the Change Journal.

Spec: US-81; "Calendar History". ADRs 0018, 0020. Layout: "Today's code, in brief" (Change Journal, Undo per Event, Listings, Unsent Changes); "By phase", P2, 182; the plan's "Answers from B2".

**Blocked by:** 181

**Status:** done

**Effort:** M

**Deleted tests:** `core/tests/change_journal.rs`, `change_journal_list.rs`, the Dangerous Undo and per-Event tests of `undo_per_event.rs`, the tests in `journal/mod.rs`, the Dangerous Undo tests in `caldav_sync.rs` and its `an_incoming_sync_is_listed_in_the_change_journal_and_not_on_undo_history`, `recurrence_scopes.rs`'s `an_unreadable_recurrence_id_in_the_change_journal_stops_freecal`, `history/undo.rs`'s `an_undo_naming_no_snapshot_takes_back_nothing` (180's note); `src/App.journal.test.ts`, the dangerous parts of `src/lib/UndoDialog.test.ts` and `windowDialogs.test.ts`, and `windowDialogs.test.ts`'s describe "the Undo History" (the Calendar History window, 207, writes its tests anew).

**Switched-off tests:**
- until ticket 183 (the interface's undo types change): `UndoDialog.test.ts`'s other tests; `windowDialogs.test.ts`'s Undo flow outside "the Undo History"; `App.events.test.ts`'s undo toast and Ctrl+Z tests; `App.import.test.ts`'s "Undo undoes its Journal Transaction" and "offers no Undo";
- until ticket 184 (An Event's History is read from the Calendar History): the core's tests of `event_history` and `App.events.test.ts`'s "has its History".

- [x] `journal/`, its tables, the hash, undo per Event, the listings, the Dangerous Undo and the carried ID column are gone from code and schema
- [x] The core interface and the window name no Journal Transaction; the generated types are rewritten; the dialog, its menu entry, the History button and the toasts' Undo button are gone
- [x] Unsent Changes are written by the `SnapshotWriter` and the Sent Event Rows compare row IDs; the send and offline tests pass unchanged
- [x] The tests above deleted or switched off with their notes; every other test passes
- [x] `GLOSSARY.md` and `CODING_STANDARDS.md` follow

## Comments

- 2026-12-02 (implementation): Started from commit 5b7e772.
- 2026-12-02 (implementation): Done. Every write is one Snapshot: the Journal Transaction merged into the Snapshot Writer, run by `history::write_snapshot` (`core/src/history/mod.rs`), which gives back a **Written** (new term: what one Snapshot Writer step did, its value and the Calendars whose Events changed, for the Signals). The Change Journal, its tables, the hash, undo per Event, the listings, `event_history`, the Dangerous Undo, the 90-day removal and the carried ID column are gone from the core, the interface, `src-tauri` and the window; Ctrl+Z and redo do nothing until 183.
  - Decision, for review: the `JournalTransaction` is merged into the `SnapshotWriter` rather than kept as a wrapper. Con: until 192 the writer also carries the read-only checks and the Unsent Change write.
  - Decision, for review: "changes nothing" compares the stored columns (`stored_columns`). Con: a second list of the columns to keep in step.
  - Decision, for review: `store/sql/journal.rs` became `store/sql/history.rs` (Unsent Change adds, deleting Calendars and accounts as `history::delete_calendar`/`delete_account`), and the Sender's Unsent Change writes moved to `store/sql/mirror/caldav.rs` under the Sync Engine's Write Permission. Con: Provider-neutral writes sit in a CalDAV file until 192, and deleting an account isn't Calendar History.
  - Decision, for review: `TransactionOrigin` is renamed `SnapshotOrigin`; a sync returns no Snapshot (`sync_account` gives the Calendar IDs); the `snapshot` CHECK tightens to `(origin = 'undo') = (undoes IS NOT NULL)`.
  - Decision, for review: tests that call a removed command or type were deleted, not switched off, as a skipped test must still typecheck: the core's `event_history` tests (in `change_journal_list.rs`), `UndoDialog.test.ts` whole (with `UndoDialog.svelte`, `undo.ts`, `skippedEvents.ts`), `windowDialogs.test.ts`'s import Undo tests, `App.events.test.ts`'s toast Undo, Ctrl+Z and hostile-undo tests, and `App.import.test.ts`'s Undo part (the test keeps its toast). Con: 183 and 184 rewrite them from git (`git show 5b7e772:<path>`). Switched off: `windowDialogs.test.ts` and `App.import.test.ts`'s "offers no Undo" (183), `App.events.test.ts`'s two "has its History" tests and the details' icon test, which names History (184).
  - Decision, for review: dead code and data went with it: the test-only Unsent Change reader, `calendar_event_row_count`, the i18n strings of the Change Journal and Undo, and the hostile fixture's `undoneDelete`, `undoneImport`, `undoLaterTitle`, `undoSkippedReadOnly`. Con: 183 adds back the strings and fixture lines it needs.
  - The send and offline tests pass with their assertions about sending unchanged; only their calls changed (no `.value`, a Snapshot in place of a Journal Transaction).
  - `GLOSSARY.md`: also the Local Store, Log, Write Permission and Guard entries name the Calendar History in place of the Change Journal. `CODING_STANDARDS.md`: "Local Store" and "Signals" follow.
  - Conformance Breaches: none.
- 2026-12-02 (user, on the decisions): all accepted. For the review: "changes nothing" gets one function that turns a `StoredEvent` into its column values, which both the Event Version insert (`history/versions.rs`) and the comparison (`stored_columns`, `history/mod.rs`) use, so the two column lists can't drift apart. 183 and 184 now name the tests 182 deleted, with where to find them.
- 2026-12-02: Review of 5b7e772..bbfdf0a.
  - Fixed (the user's ask): "changes nothing" and the Event Version insert share one list of the columns an Event Version stores, `EventVersionColumns::of` (new term: **Event Version Columns**, what an Event Version stores of an Event, compared whole; `history/versions.rs`); `stored_columns` is gone.
  - Fixed: `versions::insert` computes the derived UTC instants itself, as both its callers passed `rule::span` of the same Event.
  - Fixed: comments still naming removed concepts: the Dangerous Undo (`mass_change_guard.rs`), the Journal Transaction (`event/mod.rs`, twice), the Transaction Origin (`history/mod.rs`, `lib.rs`, `event/scope.rs`, `tests/guests.rs`).
  - Fixed: `GLOSSARY.md`'s Sent Event Rows compare each Event Version by its row ID, not its hash.
  - Fixed: the alias `let occurrence = edited;` (`Core::edit_occurrence`); five doc comments rewrapped.
  - Fixed: the layout plan's "The target module tree" and "The store of Event Versions" carry 182's shape with `(changed in ticket 182: …)`.
  - Fixed: "Deleted tests" names the three tests that went with their features and weren't listed.
  - Fixed: `App.events.test.ts`'s Read-only and guests details tests are on again, expecting only Close: nothing else tested the details' read-only text until 184. 184 puts History back into them (its Switched-off tests line says so). Con: 184 edits two tests it would otherwise only turn on.
  - Declined: renaming **Written** (`history::Written<T>`), which shares its name with `ical::write::Written` and `sync::caldav::resource::write::Written`: the name is the user's to approve or rename. Con: three types named alike until then.
  - Declined: `SnapshotWriter::synced` passes straight to `set_synced`, which the First Sync calls directly. It keeps "the token with the Snapshot" in the writer's step for the Incoming Sync, which 189's `IncomingSyncWriter` takes over. Con: two routes to one write until 189.
  - New terms: **Written**, **Snapshot Origin** (`SnapshotOrigin`, where a Snapshot's changes came from; replaces the Transaction Origin), **Event Version Columns**.
  - Conformance Breaches: none.
