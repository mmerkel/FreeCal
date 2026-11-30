# 235: Pinning a floating Recurring Event keeps its UNTIL's wall time

**What to build:** from the review of 232's decision 4. A new version of a floating Recurring Event, from a file or a server, is read with its floating times pinned to the Display Time Zone (`core/src/ical/read/mod.rs`), and `rule::imported` (`core/src/event/rule.rs`) writes its UNTIL as the UTC instant of that wall time in that zone. When the Event was pinned to another zone before, the new version keeps that zone (ADR 0007, rule 2; `fields_over`, `core/src/event/mod.rs`, for an import and for Propagate), but its rule is built there with the UTC UNTIL unchanged. The last start the rule allows then moves by the difference between the two zones' offsets:

- the last Occurrence is dropped, with no failure shown, when it falls in those hours (pinned to New York, read in Berlin: six hours);
- a rule whose UNTIL is its first start no longer builds, and the import or Propagate returns `InvalidRepeat` (since 232; before, the next read stopped FreeCal).

Found by reading the code, not yet reproduced in a test.

- Moving an Event's times to the zones of the pinned version rewrites its rule's UNTIL to the same wall time in the new start zone, in the form `rule::imported` writes it (a UTC instant for a timed Event).
- One rule for every case: the step that moves an Event's times into other zones (`EventTimes::in_zones_of` with `EventFields::set_times`) is the one place that rewrites the UNTIL, so no caller can move the times and keep the old instant.
- With the UNTIL rewritten, pinning can no longer make a rule that doesn't build; if `fields_over` and `as_propagated` (`core/src/sync/caldav/resource/mod.rs`) then fail in no other way, they stop returning `Result` (232 added it).

Spec: "Untrusted content". ADR 0007. ADR 0021.

**Blocked by:** none

**Status:** ready-for-agent

**Effort:** S

- [ ] A test imports a new version of a floating Recurring Event pinned to a zone west of the Display Time Zone, its UNTIL on the last Occurrence, and finds that Occurrence kept
- [ ] The same with the UNTIL on the first start: the import succeeds with one Occurrence, not `InvalidRepeat`
- [ ] The same through Propagate (`core/tests/caldav_sync.rs`, `floating_times`)
- [ ] The UNTIL written back is the UTC instant of the same wall time in the pinned zone

## Comments
