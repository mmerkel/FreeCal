# 226: The rest of the core reports every failure

**What to build:** The core's code outside 225 follows ADR 0021 ("No failure is silent"): `core/src/caldav.rs` (the CalDAV client's HTTP and XML), `core/src/store/`, `core/src/sync/` (but `sync/caldav/resource/`, which goes in 187), `core/src/sync_status.rs`, `core/src/sync_scheduler.rs`, `core/src/lib.rs`, `core/src/clock.rs`, `core/src/guests.rs`, `core/src/view.rs`, `core/src/import/`. `core/src/journal/` is left out: it goes in 182. Ticket of 2026-11-29, from writing the ADR.

- Each `.ok()`, `unwrap_or…`, `filter_map`, `let … else { return/continue }` and `Err(_) =>` is either no failure or reported by the ADR's order. Where a server's answer can't be read, the default is a Sync Error or a returned error, not a Log line.
- Logging a repeating failure once is 228, not this ticket.

Spec: "Untrusted content", "Sync". ADR 0021. `CODING_STANDARDS.md`, "Failures".

**Blocked by:** none

**Status:** done

**Effort:** M

- [x] Every discard in the files above is no failure or reported; the ticket comment lists each with how, grouped by file
- [x] Each failure that is newly failed or returned has a test that meets it
- [x] Each new Log line holding untrusted text is built by a function a test checks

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

Second session, started from commit 15d2867.

Decisions (approved by the user, 2026-11-29):

- **A server answer the CalDAV client can't read fails the request with `CoreError::NotCalDavServer`**, which a sync shows as a Sync Error and adding an Account as its error, where it was skipped: a `response` without an href, an href FreeCal won't follow (another scheme, a login in it, `https` to `http`), a Calendar member on another server, a fetched object without its `calendar-data` (but one gone since the listing, status 404, which the next Incoming Sync finds), a calendar home FreeCal won't follow, and a `calendar-timezone` FreeCal can't read (it was taken as the Display Time Zone, which moves the Calendar's floating times). A stored href FreeCal won't follow against the Calendar's address fails the same way, as `Client::put` already did. The ticket's rule ("a server's answer that doesn't read is a Sync Error or a returned error"), one rule for every response. Strongest con: one odd response stops the whole Calendar from syncing (or the Account from being added), where skipping it synced the rest; a server with a custom `calendar-timezone` FreeCal can't map can't be synced at all until ticket 230-style remedies exist.
- **An unknown system time zone is a `warn` Log line once per run of FreeCal** (`SystemClock::time_zone`, `clock.rs`), and FreeCal goes on in UTC (case 3: nothing in the core can act on it, the user sees the times in UTC). Strongest con: the user who wonders why the times are in UTC learns it only from the Log; a toast would need the window (227).

Every discard of the files left, grouped by file:

- `caldav.rs` (the CalDAV client's HTTP and XML):
  - 142, 467, 623 `map_err(|_| InvalidServerUrl)`: returned.
  - `discover`: the user addresses' `unwrap_or_default`: no failure (a server without `calendar-user-address-set` gives none; RFC 6638 makes it optional). The homes' `filter_map(follow_href)`: now fails with `NotCalDavServer` (decision above); no home property: an empty list, which fails as before. `available_calendar`'s `None`s: now `Result<Option<…>>`; a resource of the home that isn't a Calendar or takes no Events: no failure; no href or one not followed: `NotCalDavServer`.
  - `all_events`' `listing.zone.unwrap_or(display)`: no failure (`listing` always asks for the zone; `None` is only `sync_collection`'s, which doesn't ask).
  - `changes`: the Known Server Resources' paths (`filter_map`) and `fetch_too`'s (`if let Some`): now fail with `NotCalDavServer`. The `held.get` `filter_map`s: lookups, no failure (a path not held is new, a removed path not held is no news). The removed paths' `filter_map`: gone; the removed hrefs are now made from the held paths, sorted.
  - `put`'s ETag header `to_str().ok()`: no failure (an ETag header that isn't text names no exact text, like a weak one; FreeCal fetches the object again, as RFC 4791 §5.3.4 has it do).
  - `write`'s 403 body `unwrap_or_default` and `refusal`'s: no failure (the request fails either way; a body that can't be read names nothing, which counts as the privileges', and the server's text is only a detail of `ServerRefused`).
  - `listing`'s and `sync_collection`'s `member`: now `Result<Option<String>>`; the Calendar itself or another collection: no failure; no href, an href not followed or on another server: `NotCalDavServer`.
  - `multiget`'s `filter_map`: through `fetched` (new function), decision above.
  - `send`'s `Location` `ok()`s: reported (a redirect without a usable `Location` is answered by `read_multistatus` as `ServerRefused` with its status).
  - `calendar_zone`'s `unwrap_or(display)`: now `Result<Tz>`; no `calendar-timezone`: the Display Time Zone, no failure; one FreeCal can't read: `NotCalDavServer`.
  - `read_multistatus`' body `unwrap_or_default`: reported (an empty text parses as nothing, `NotCalDavServer`).
  - `follow_href`'s `ok()`: returned (`None`); each caller now reports it.
  - `available_calendar`'s name `unwrap_or_else(last_segment)` and `last_segment`'s: no failure (a Calendar without a name is named after its address).
  - `calendar_colour`'s `unwrap_or_default` and `.ok()`: no failure (a server Calendar without a usable colour gets the default colour, as the first session decided for `unguarded.rs:77`).
  - `Element::found`'s `filter_map`: no failure (a `propstat` without `prop` holds no property).
  - `parse`'s `.ok()?`s: returned (`None` for XML that isn't well-formed; `read_multistatus` makes it `NotCalDavServer`, `write_refusal` a 403 naming nothing).
  - The tests' `filter_map(member)`: rewritten.
- `sync/`:
  - `caldav/mod.rs:59, 61` (`ignored_to_fetch`): lookups, no failure (an asked href not known is new; a Known Server Resource without a UID keeps none).
  - `caldav/mod.rs:127` (`read_caldav_resource`'s `let Ok … else`): reported, as an Ignored Resource fetched again on every Incoming Sync with a `warn` Log line once (`unreadable_line`, tested), ADR 0021's own example of case 3.
  - `caldav/incoming.rs:286` (`keep`'s `let Some(index) … else`): no failure (no candidate holds the UID, so none keeps it).
  - `caldav/sender.rs:173` (no stored ETag): reported, a Send Failure (`WaitingForServerVersion`).
  - `mod.rs:250` (`SendFailure::from_stored`): the Local Store reader's attempt; `None` stops FreeCal (first session).
- `sync_status.rs`: 90 (`SyncOutcome::from_stored`): as `SendFailure`'s. 278, 282: lookups, a Calendar or Account not syncing is idle. 431 and `read_to_send` (496): reported, a `warn` Log line with the Local Store's error and no Signal (case 3: the change it follows is made, failing the command would say it wasn't, and the next Signal says it all again).
- `sync_scheduler.rs:89`: no failure (no one asked for the sync, so FreeCal started it).
- `clock.rs:25-27`: decision above; the line naming the zone is built by `unknown_zone_line`, tested.
- `lib.rs`: 234 (the keyring label's host): no failure (an `http(s)` URL always has one; the label is only what the system keyring shows). 304 (`let … else` on the remote): no failure (the Local Account's Calendars are added without one). 672 (`remote`'s `let … else` on the server and the keyring key): no failure for the Local Account; a CalDAV Account whose keyring key is NULL was taken for it, so its sync did nothing unseen: `Store::account_keyring_key` (`store/sql/mod.rs`) now reads the key by the Provider, and a CalDAV Account's NULL key stops FreeCal (the first session had it as no failure); test `a_caldav_account_without_its_keyring_key_stops_freecal` (`local_store.rs`).
- `guests.rs:66` (`attendees`' `unwrap_or_default`): now `Option`; the Mirror's only caller (`write_object`, `store/sql/mirror/caldav.rs`) `expect`s it, as a Server Object is mirrored only once read, or as FreeCal wrote it.
- `import/mod.rs`: 244 (`skipped += 1`): returned in the Import outcome. 359, 366, 368, 380 (`map_err(|_| …)`, `let Ok … else`): returned, `ImportUnreadable`/`ImportTooLarge`. 370 (an entry that is no `.ics` file): no failure (a zip's other entries aren't calendar files).
- `view.rs`: none left.

Tests: `a_member_freecal_cant_follow_is_an_answer_not_from_a_caldav_server`, `a_calendar_in_a_home_that_freecal_cant_follow_is_an_answer_not_from_a_caldav_server`, `a_homes_other_collections_are_no_calendars`, `a_fetched_object_is_read_or_gone_or_an_answer_not_from_a_caldav_server`, `a_calendar_zone_freecal_cant_read_is_an_answer_not_from_a_caldav_server` (`caldav.rs`), `a_calendar_home_freecal_wont_follow_fails_adding_the_account` (`caldav_discovery.rs`), `the_log_line_of_an_unknown_system_time_zone_escapes_its_name` (`clock.rs`); `a_caldav_account_without_its_keyring_key_stops_freecal` (`local_store.rs`); `a_calendars_members_leave_out_itself_and_collections` rewritten from the test that had them skip other servers.

Switched-off tests: none turned off or on.

New terms: none.

Conformance Breaches: none.

2026-11-29: Review of bc65282..d3eb39a.

- Fixed: newly failed values had no test (box 2). Added `every_reader_of_a_loose_table_stops_on_a_value_that_doesnt_read` (`store/sql/mod.rs`: `calendar_urls`, `server_calendars`, `server_calendar_states`, `known_server_resources`, `uid_at`, `has_guests`' attendees, `journal_transactions`, `journal_event_modifications`), `a_stored_etag_that_doesnt_read_stops_freecal` (`store/sql/mirror/caldav.rs`), `a_sync_record_with_half_its_last_sync_names_the_missing_half` and `a_stored_href_freecal_wont_follow_is_a_sync_error` (`tests/caldav_sync.rs`, for `changes`' stored and `fetch_too` hrefs, one closure). `event_uids` needs none: an Event's UID is in a `STRICT` table and always reads.
- Fixed: a Sync Record with half its last sync always named the outcome's column (`sync_record`); it now names the half that is missing.
- Fixed: a CalDAV Account's NULL Own Addresses were read as the Local Account's none, so every attendee counted as a guest (`has_guests`, `store/sql/mod.rs`); a Server Object is a CalDAV Account's, so they now stop FreeCal. Test `a_caldav_account_without_own_addresses_stops_freecal`. The journal tests' `Pulled` fixture (`journal/mod.rs`) mirrored into the Local Account's Calendar, which FreeCal never does; it now uses a server Calendar.
- Fixed: the same for a CalDAV Account's NULL `url` or `username`, which `list_accounts` read as an Account without a server, so `Core::remote` (`lib.rs`) returned none and its sync did nothing unseen, as the second session found for the keyring key. `list_accounts` now reads the server by the Provider. `account_keyring_key` returns `AccountNotFound` for no Account, where none meant both that and the Local Account. Test `a_caldav_account_without_its_server_stops_freecal`.
- Fixed: a fetched object on another server was kept (`fetched`, `caldav.rs`), where a listed member there fails (`member`), against decision 1 of the second session. One rule, `member_url` (new term below), now makes the address of every member: `member`, `fetched`, `changes`' stored hrefs and `Client::object_url`, so `put` and `delete` no longer send a write, with the password, to a stored href on another server. Tests: the other-server case in `a_fetched_object_is_read_or_gone_or_an_answer_not_from_a_caldav_server`, `a_stored_href_of_another_server_is_written_to_by_no_request`. Strongest con: a server that answers a multiget with its objects' hrefs on another host (none known) can't be synced.
- Fixed: the positive-width rule was written twice (`set_sidebar`, `unguarded.rs`, and the reader); both now ask `SidebarWidth::new` (`store/sql/mod.rs`).
- Fixed: a stale two-line doc comment on `account_keyring_key`; `uid_event` built its Stored Row twice.
- Fixed: Conformance Breach 3 was narrowed by this ticket but recorded as "none"; `conformance.md` now says every stored value goes through `stored`.
- Declined: the `expect` that a mirrored Server Object's attendees read (`write_object`, `store/sql/mirror/caldav.rs`) holds by its callers, not a type. Breaking it is a bug, which ADR 0021 has panic. Strongest con: a future caller mirroring unread data panics FreeCal on server text, which a type would have refused at compile time.
- Follow-up: 233, a Known Server Resource is held by its path. `changes`' map of held resources by path (`held`, `caldav.rs`) keeps one of two hrefs of an object without a word, since the Mirror keeps the server's form and `put` the path.

New terms: **Member URL** (`member_url`, `caldav.rs`), the address of an object of a Calendar as FreeCal follows it: one of the Calendar's server, by a scheme and without a login FreeCal follows (new term).

Conformance Breaches: breach 3 narrowed (every stored value reads through one reader that stops FreeCal).
