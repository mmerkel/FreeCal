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

2026-11-29, from the review of 229: in `core/src/store/`, a stored value that doesn't read is a Local Store Malfunction (ADR 0021, case 1, as amended): it stops FreeCal through `malfunction` (`store/sql/mod.rs`), naming its Stored Row, rather than being returned as `CoreError::Store`, defaulted or skipped. 229 did this for an Event's stored times and rule and an Unsent Change's recurrence ID; left are the other values of the loose tables, among them the `calendar_id`, `uid` and `since` of `unsent_change` and the IDs of `journal_event_modification` (read with `?` in `unsent_changes_of` and `read_journal_event_modifications`), and the rows `readable` skips.

Started from commit bc65282.

Decisions, for review:

- **Every stored value of every table is read through one reader that stops FreeCal when it doesn't read** (`stored`, `store/sql/mod.rs`), the loose tables' and `app_state`'s too, not only the values the 229 comment names: a stored view, appearance, switch, sidebar width or colour FreeCal didn't write stops FreeCal rather than falling back to its default, and an Account of an unknown Provider stops it rather than failing `list_accounts` with `CoreError::UnknownProvider` (gone). One rule for every stored field (CLAUDE.md, long-term consistency). Strongest con: a hand-made change to a harmless setting, such as the sidebar's width, stops FreeCal at every start until the user mends the Local Store by hand, where a default would have lost nothing.
- **A Stored Row is named by its row ID in every table** (`StoredRow`), `journal_event_modification`'s too (229 named it by its Journal Event ID), with its Calendar's ID only where the row has one: `account`, `app_state` and `journal_transaction` rows are named without. Strongest con: a Journal Event Modification's line no longer names the Event, only the row; the row is what a user mending by hand looks up.
- **The sidebar width the window sets must be a positive number** (`set_sidebar`, `store/sql/unguarded.rs`), else `CoreError::InvalidSidebarWidth` (new error, in place of `UnknownProvider`), so that the Local Store holds only widths its reader reads back. Strongest con: a window bug that sends a width of 0 now shows an error where it was ignored.

Done in this session (store/):

- `store/sql/mod.rs`: `readable` (skipped rows of the wrong type in `calendar_urls`, `server_calendars`, `server_calendar_states`, `account_sync_records`, `event_uids`) goes: such a row stops FreeCal. `integer`/`text` ("none for another type": the Sync Records, `journal_transactions`, `read_journal_event_modifications`, `unsent_changes_of`) go. `has_guests`: attendees of another type or not JSON counted as a Guest, Own Addresses as none; now both stop FreeCal (`guests::read_stored`; `guests::has_guests` takes read lists). `list_calendars`' colour `unwrap_or_default`, `View::parse`/`Appearance::parse` defaults, `stored_switch` and `sidebar_state` defaults: now stop FreeCal. `sync_record`: an outcome or time that doesn't read left its part out (`SyncRecord::from_stored`, gone); a time without an outcome or the reverse now stops FreeCal too. `unsent_changes_of`: `since` read as the Unix epoch and a Send Failure as none when they didn't read (`UnsentChange::of_event_row`, `event/mod.rs`); `KeptUnsentChange` now holds them read, and they stop FreeCal. `read_journal_event_modifications`: its IDs, `uid`, `hash`, `undone`, `made_title`'s `unwrap_or_default` now through `stored`. `calendar_event_row_count`'s `unwrap_or_default`: an `expect` (a count is never negative). `account_keyring_key`'s `flatten`: no failure (no row, or NULL: the Local Account has no key).
- `store/sql/mirror/caldav.rs`: `known_server_resources` (was `readable`), `uid_at`, the ETag reader through `stored`.
- `store/sql/unguarded.rs:77`: `available.colour.unwrap_or_default()`: no failure, a server Calendar without a usable colour gets the default colour (as `Colour::default` now says).
- `store/mod.rs:357-358` (`unwrap_or_else(panic!)`, `unwrap_or_default` of a line): a test's source scan, no failure.
- Tests: `an_account_with_an_unknown_provider_stops_freecal` (`local_store.rs`), `an_invalid_stored_colour_stops_freecal` (`local_calendars.rs`), `a_stored_unsent_change_that_cant_be_read_stops_freecal` (`offline_editing.rs`), `an_unknown_stored_appearance_stops_freecal`, `unknown_stored_switches_stop_freecal` (`settings.rs`), `an_unreadable_stored_shown_flag_stops_freecal`, `an_unreadable_stored_width_stops_freecal`, `a_width_that_isnt_a_positive_number_is_refused` (`sidebar_state.rs`), `an_unknown_stored_view_stops_freecal` (`view_state.rs`), `a_stored_last_sync_that_doesnt_read_stops_freecal` and `a_stored_sync_error_is_made_plain_again` (`sync_status.rs`), each rewritten from a test of the old default; `a_malfunction_names_the_row_and_the_field` covers a row without a Calendar; `assert_malfunction` accepts one.

Left, for the next session of this ticket (boxes stay open):

- `caldav.rs`: 208, 213, 216, 236, 277, 319, 324, 345, 365, 425, 473, 489, 516, 544, 629-630, 671, 692, 733-735, 773, 801, 860, 867, 871, 1054, 1067-1124 (the XML reader's `.ok()?`), 1410: not yet checked. The ticket's rule: a server answer that doesn't read is a Sync Error or a returned error.
- `sync/`: `caldav/mod.rs` 59, 61, 127; `caldav/incoming.rs:286`; `caldav/sender.rs:173`; `mod.rs:250` (`SendFailure::from_stored`, now only the reader's attempt).
- `sync_status.rs` 90 (`from_stored`, now the reader's attempt), 296, 300, 459, 514, 712; `sync_scheduler.rs:89`; `clock.rs:25-27` (an unknown system time zone taken as UTC); `lib.rs` 234, 304, 672; `guests.rs:66`; `import/mod.rs` 244, 367.
- The `Err(_)`/`map_err(|_| …)` sites in `import/mod.rs` (352-380): checked as returned (`ImportUnreadable`), to list.

New terms: none.

Conformance Breaches: none.
