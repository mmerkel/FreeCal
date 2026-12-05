# 255: An imported Recurring Event replaces everything with its UID

**What to build:** decided with the user on 2026-12-03, in the grilling on how recurrence IDs are stored and compared (ADR 0022). With "update existing", an imported Recurring Event replaces the stored Events with its UID, but keeps stored Exceptions that are Events of their own, stored alone or changing none of its Occurrences, and joins them to it (`Loaded::take`, `core/src/event/mod.rs`). Two of them can then be for one Occurrence, and an import follows another rule than an Incoming Sync, which replaces the whole UID.

- **One rule:** an imported Event that isn't an Exception, whether it repeats or not, replaces everything with its UID in the Calendar. An Exception the file has too is replaced by the file's, one it lacks ends, all in the import's Snapshot. An Exception imported alone (`Loaded::take_exception`) still adds or replaces its own Occurrence only.
- **The result says so:** the import's result counts the changed Occurrences that were removed, those the file has no Exception for, and the window shows the number where there are any (ADR 0021).
- The step that rewrites stored Exceptions as they join goes.

Spec: "Untrusted content". ADR 0022; ADR 0021. Layout: "By phase", P2, 255.

**Blocked by:** none

**Status:** done

**Effort:** S

- [x] An Exception stored alone, then its Recurring Event imported without it, with "update existing": the Exception is gone, the Occurrence shows at the rule's time, and the result counts one removed (test through the core interface, written first and failing)
- [x] The same where the file has its own Exception for that Occurrence: the file's shows, and none counts as removed
- [x] Two Exceptions stored alone that are one Occurrence of the Recurring Event that arrives leave at most one
- [x] "Skip" and "copy" leave the stored Events as they are
- [x] An Undo of the import brings the removed Exceptions back
- [x] The window shows the number removed, through `t`, and nothing about it when there is none

## Comments

- 2026-12-03 (with the user): reverses the part of ticket 88 by which an Exception stored alone stays and joins. Strongest con, accepted: after an invitation to one moved Occurrence, an older file of the whole Recurring Event moves that Occurrence back. It happens only with "update existing", the result says so and an Undo brings it back.
- 2026-12-05 (`/implement-redesign`): Started from commit 4d1f5aebb878e96a0dc06967b5de8618ead87519.
  - **Decision, for review:** `removed` counts the distinct Occurrences, against the imported Recurring Event, of the stored Exceptions deleted that the file has no Exception for. An Exception for a cancelled Occurrence counts, as do those removed when the imported Event doesn't repeat. Strongest con: an Exception for a cancelled Occurrence changes none of the Occurrences the Recurring Event shows, so the count can name more than the series seems to have lost. The user saw it as an event, though, and it is gone.
  - **Decision, for review:** the toast adds "{count} events changed on their own were removed, as the file doesn’t have them." (`import.removed`), using the scope question's words for an Exception. Strongest con: an Exception stored alone showed as a single event, not as one changed in a series, so the user may not recognise it by those words.
  - Built: `Loaded::take` (`core/src/event/mod.rs`) deletes every stored Exception the file lacks, Events of their own too, and returns how many Occurrences that removed. The rewrite of a joining Exception's recurrence ID is gone. `ImportOutcome::removed` (`core/src/import/mod.rs`) sums the counts, and `runImport` (`src/lib/windowDialogs.svelte.ts`) adds a sentence to the toast where there are any.
  - Rule "One rule" applied: the places that replace a UID's Event Rows are `Loaded::take` (import, changed here) and `propagate_to_event_rows` (Incoming Sync, which already deletes every Event Row it doesn't pair). `Loaded::take_exception` adds or replaces its own Occurrence only, as before.
  - Tests of the old joining rewritten, not switched off: in `recurring_events.rs` (`exceptions_alone`), the Exception now arrives after its Recurring Event, and one for a cancelled Occurrence is removed. In `caldav_sync.rs` (`exceptions_alone`), the imported file carries the Exception too. In `import_run.rs`, the test of a stored Exception joining in its start's form is deleted with the feature. ADR 0012 still says a stored Exception's recurrence ID takes its start's form "when a Recurring Event arrives for an Exception the Calendar holds alone". ADR 0022 overrides it, and ticket 256 rewrites recurrence ID forms.
  - New terms: none. Switched-off tests: none switched off or on.
  - Conformance Breaches: none.
