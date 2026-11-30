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

**Status:** ready-for-agent

**Effort:** M

- [ ] A test imports a new version of a floating Recurring Event pinned to a zone west of the Display Time Zone, its `UNTIL` on the last Occurrence, and finds that Occurrence kept; the `UNTIL` stored is the UTC instant of the same wall time in the Pinned Zone
- [ ] The same with the `UNTIL` on the first start: the import succeeds with one Occurrence, not `InvalidRepeat`
- [ ] The same through Propagate (`core/tests/caldav_sync.rs`, `floating_times`) and through an Incoming Sync
- [ ] A new version that adds an Exception for an Occurrence without one: the new Exception gets the Recurring Event's Pinned Zone, by import and by Incoming Sync
- [ ] A floating Recurring Event with an `EXDATE` in UTC, pinned west of the Display Time Zone: the excluded Occurrence stays cancelled after a new version
- [ ] A UID never pinned before is pinned as today (Calendar's zone, else the Display Time Zone); a version with one floating end takes the other end's zone
- [ ] A test for the decision above: a Recurring Event and an Exception pinned to different zones
- [ ] `EventTimes::in_zones_of` is gone

## Comments

- 2026-11-30: Rewritten from "Pinning a floating Recurring Event keeps its UNTIL's wall time" (rewrite the `UNTIL` where times move into the pinned zones, effort S). That fixed the `UNTIL` alone; reading in the Pinned Zone also fixes new Exceptions and zoned `EXDATE`s, with no step that moves times afterwards. Floating times among the Unimplemented Fields are noted in 186 and 73.
