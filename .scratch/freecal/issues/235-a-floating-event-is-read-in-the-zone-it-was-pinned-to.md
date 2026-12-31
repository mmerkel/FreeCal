# 235: A floating Event is read in the zone it was pinned to

**What to build:** from the review of 232's decision 4. Today the reader pins a floating time to the Display Time Zone, or to the Calendar's zone (`core/src/ical/read/mod.rs`, `Zones::times`), before it knows whether the UID's Events were pinned to another zone. The previous zone is then put back afterwards, start and end only (`fields_over` with `EventTimes::in_zones_of`, `core/src/event/mod.rs`, for an import and for Propagate). Everything else read in the wrong zone keeps it:

- the rule's `UNTIL`, which `rule::imported` (`core/src/event/rule.rs`) already wrote as a UTC instant in the reading zone: the last start the rule allows moves by the difference between the offsets, so the last Occurrence is dropped with no failure shown (pinned to New York, read in Berlin: six hours), and a rule whose `UNTIL` is its first start no longer builds, so the import or Propagate returns `InvalidRepeat` (since 232);
- a new Exception, for an Occurrence with no stored Exception yet: it is created as read (`write_paired`), in the reading zone, while its Recurring Event keeps the zone pinned before;
- untrusted content against RFC 5545: an `EXDATE` with a `TZID` or in UTC in a floating Event is put into the Normal Form against the reading zone and then not moved, so a cancelled Occurrence comes back; a UTC `UNTIL` in a floating Event keeps its wall time rather than its instant.

Found by reading the code, not yet reproduced in a test.

The fix is one rule for every case: a floating time is pinned once, while it is read, to the zone it ends up in, so nothing is moved afterwards.

- **The zone to pin to, per UID:** the reader takes it per UID instead of one zone per file. For a UID with Events in the Calendar that were pinned, it is their Pinned Zone (ADR 0007, rule 2); otherwise the zone used today (rule 1: the Calendar's zone, else the Display Time Zone). Rule 3 is unchanged: one floating end takes the zone of the other. The zone applies only to a version floating at both ends, as rule 2 says.
- **Where it applies:** the import (`import::preview` and the run), a CalDAV Incoming Sync (`read_caldav_resource`, `core/src/sync/caldav/mod.rs`, both callers in `core/src/sync/caldav/incoming.rs`), and Propagate, which reads its Server Object in UTC today (`read_vevent`, `core/src/sync/caldav/resource/mod.rs`) and then reads it in the Pinned Zone of the Event Row it writes into. The import preview's count of Events pinned per zone (rule 5) then counts the zones they keep.
- **What goes:** the re-pinning in `fields_over` and `EventTimes::in_zones_of`. If `fields_over` and `as_propagated` then fail in no other way, they stop returning `Result` (232 added it).
- **decision, for review:** a UID whose stored Events were pinned to different zones (possible today through the new-Exception case above) reads in the zone of its Recurring Event if that is pinned, otherwise of its first pinned Exception by ID. Con: an Exception pinned elsewhere moves to that zone at its next new version, with no note to the user; until now each Event kept its own.

Spec: "Untrusted content". ADR 0007. ADR 0012. ADR 0021.

**Blocked by:** none

**Status:** done

**Effort:** M

- [x] A test imports a new version of a floating Recurring Event pinned to a zone west of the Display Time Zone, its `UNTIL` on the last Occurrence, and finds that Occurrence kept; the `UNTIL` stored is the UTC instant of the same wall time in the Pinned Zone
- [x] The same with the `UNTIL` on the first start: the import succeeds with one Occurrence, not `InvalidRepeat`
- [x] The same through Propagate (`core/tests/caldav_sync.rs`, `floating_times`) and through an Incoming Sync
- [x] A new version that adds an Exception for an Occurrence without one: the new Exception gets the Recurring Event's Pinned Zone, by import and by Incoming Sync
- [x] A floating Recurring Event with an `EXDATE` in UTC, pinned west of the Display Time Zone: the excluded Occurrence stays cancelled after a new version
- [x] A UID never pinned before is pinned as today (Calendar's zone, else the Display Time Zone); a version with one floating end takes the other end's zone
- [x] A test for the decision above: a Recurring Event and an Exception pinned to different zones
- [x] `EventTimes::in_zones_of` is gone

## Comments

- 2026-11-30: Rewritten from "Pinning a floating Recurring Event keeps its UNTIL's wall time" (rewrite the `UNTIL` where times move into the pinned zones, effort S). That fixed the `UNTIL` alone; reading in the Pinned Zone also fixes new Exceptions and zoned `EXDATE`s, with no step that moves times afterwards. Floating times among the Unimplemented Fields are noted in 186 and 73.
- 2026-11-30 (implementation): Started from commit ad8c9c7.
  - **Decision, approved 2026-11-30: a copy keeps the zone of the UID it copies.** The preview reads the file before the user picks what happens to Events the Calendar has, so with `ExistingEvents::Copy` the copy, under a new UID, is read in the Pinned Zone of the existing UID. Strongest con: a copy is a new Event, which ADR 0007's rule 1 would pin to the Display Time Zone at that moment.
  - **Decision, approved 2026-11-30 (the ticket's):** a UID pinned to several zones reads in its Recurring Event's Pinned Zone, else its first pinned Exception's by ID, as written above. Its reason is RFC 5545, not the bug this ticket ends (there are no Local Stores from before it): each `VEVENT` has its own times, so an Exception with a zone at one end only, in a floating Recurring Event, is pinned to the zone of its other end (rule 3), and a UID with only Exceptions, Events of their own (ticket 88), needs one of theirs to keep rule 2. Strongest con: when the Recurring Event isn't pinned, a zone one Exception took from its own end decides for the whole UID. Built once in SQL (`Store::pinned_zones`, `core/src/store/sql/mod.rs`, for the import preview and Incoming Sync) and once over the loaded Events (`Loaded::pinned_zone`, `core/src/event/mod.rs`, for the sender), in the same order; tested from data RFC 5545 allows by `read_in_the_pinned_zone::a_uid_pinned_to_several_zones_reads_in_its_recurring_events`, `…_whose_recurring_event_isnt_pinned_reads_in_its_first_pinned_exceptions` and `exceptions_without_their_recurring_event_keep_their_pinned_zone` (`core/tests/import_run.rs`), no longer by changing the Local Store.
  - Built: the iCalendar reader pins a floating time once, while it reads, to its UID's zone: `PinningZones` (new term: the zone each UID's floating times are pinned to while read, its Pinned Zone or else the zone of ADR 0007's rule 1; `core/src/ical/read/mod.rs`). `read_vevent` reads the UID first. The import preview and the CalDAV Incoming Sync build it from the Calendar's Pinned Zones; the sender reads a Server Object in the Pinned Zone of the UID's Event Rows, else UTC as before. The re-pinning in `fields_over` and `EventTimes::in_zones_of` went; `fields_over` returns `EventFields`, and `as_propagated` went, being `EventFields::from` without the re-pinning. `EventFields::pinned_zone` (`core/src/event/times.rs`) is the one place an Event's Pinned Zone is taken (`Opened::to_event` uses it too).
  - Tests: `read_in_the_pinned_zone` (`core/tests/import_run.rs`) for the import; `floating_times` (`core/tests/caldav_sync.rs`) for the Incoming Sync; `an_event_pinned_west_of_the_display_time_zone_is_sent_into_its_floating_server_object` (`core/tests/caldav_send.rs`, not `caldav_sync.rs`, where the box points, as its rename helper is there) for the sender's read. Each failed before the change but the Tokyo-fallback one, which held already as each Exception kept its own zone (since rebuilt from valid data, above). Box 6's Calendar's-zone and one-floating-end cases are the existing tests (`caldav_first_sync.rs`'s `are_pinned_to_the_calendars_own_time_zone`, `import_run.rs`'s `an_update_floating_at_one_end_takes_the_zone_of_the_other`, `caldav_sync.rs`'s `one_floating_end_of_a_new_version_gets_the_zone_of_the_other`), plus the new `a_uid_never_pinned_is_pinned_to_the_display_time_zone`.
  - Switched-off tests: none turned off, none named this ticket.
  - Departures: recorded under 235 in the layout plan; its Propagate row's line numbers updated.
  - Conformance Breaches: none.
- 2026-11-30: Review of ad8c9c7..a0afb09.
  - Fixed: the Pinned Zones of a Calendar's UIDs (`Store::pinned_zones`, `core/src/store/sql/mod.rs`) filtered on the stored flags `zone_pinned` and `all_day` in SQL and parsed `start_zone` itself, so a flag that didn't read skipped its row with no Local Store Malfunction. It now reads each Event Row's fields as every Event's are (`event_fields`) and takes the zone with `EventFields::pinned_zone`, the one rule for a stored Event's Pinned Zone.
  - Fixed: the doc line of the Recurring Event of a loaded UID (`Loaded::recurring`, `core/src/event/mod.rs`) had slid onto `Loaded::pinned_zone`'s doc.
  - Fixed (box 3, partial): the Incoming Sync test of an `UNTIL` on the last Occurrence now checks the stored `UNTIL` (`floating_times`, `core/tests/caldav_sync.rs`); the sender's read of a Server Object had a test for the `UNTIL` on the first start only, which passed with the sender reading in UTC. `sent_in_the_pinned_zone` (`core/tests/caldav_send.rs`) adds the `UNTIL` on the last Occurrence, renamed in Berlin, which fails without the read in the Pinned Zone.
  - Fixed: tests for the preview's count of Events pinned per zone (rule 5) after a new version, and for the approved decision that a copy keeps the zone of the UID it copies (`read_in_the_pinned_zone`, `core/tests/import_run.rs`).
  - Fixed: the layout plan's Incoming Sync and Mirror rows had stale line numbers; its 235 line said `EventFields::pinned_zone` is the one place a pinned Event's zone is taken, while the import preview takes an Imported Event's (`import::pinned_zone`). It now says a stored Event's.
  - Declined: one function for the Imported Event's and the stored Event's Pinned Zone. They are different types and the rule is one line. Con: two copies of that line.
  - Declined: one order for the UID's Pinned Zone where it is built twice, in SQL for a Calendar and over a loaded UID for the sender. Their docs link each other; the import tests cover the SQL order. Con: the sender's order has no test with several zones, so a drift there goes unnoticed.
  - Declined: one constructor for `PinningZones` from a Calendar, for the two callers (`preview_import`, `core/src/lib.rs`; the Incoming Sync, `core/src/sync/caldav/incoming.rs`). It would make the iCalendar reader depend on the Local Store. Con: a third caller could forget the Pinned Zones.
  - Declined: renaming `PinningZones::of` and its field `otherwise`; private, and read as "the zone of a UID", "otherwise". Con: `of` says little out of context.
  - Not a finding: a new Exception of a floating Recurring Event is sent with `RECURRENCE-ID;TZID=…`, as 176's decision 6 wrote.
  - New terms: `PinningZones`, approved by the user 2026-11-30.
  - Conformance Breaches: none. The skip in `Store::pinned_zones` that the implementation added, under open breach 3, ended in this review.
