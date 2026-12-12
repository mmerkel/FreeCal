# 184: An Event's History in its details

**What to build:** The view of one Event's versions (US-148), read from the Calendar History, without an undo of its own (ADR 0018, "An Event's History"). It brings back the History button that 182 took out of the Event's details. Old ticket 160 (`git show design/snapshot-line:.scratch/freecal-v1/issues/160-event-history-in-its-details.md`) without three lines that need later tickets: "changed in fields FreeCal doesn't show" is 186's, "since before <date>" 185's, "replaced by the server's version" 190's.

- **The core** (`history/event_history.rs`; `Core::event_history` takes the Combined Event Key) reads the Event Versions of the key's UID in the order of `begin`, newest first, each with the time and origin of the Snapshot it began with. A Snapshot in which the Event didn't exist (deleted, then brought back by an Undo or a sync) shows as a line "deleted".
- **For an Occurrence** of a Recurring Event the history is the Recurring Event's; for an Exception its own, followed by the Recurring Event's from before the Exception existed.
- **Each line** says when, what made it (the Snapshot's origin in words; the Calendar History window, 207, reuses them) and which managed fields differ from the version before, with the old and the new value. An edit back by hand shows a line, and so does an Undo, whose copy is a new version (ADR 0018). A version an Incoming Sync Snapshot began shows "changes from the server".
- **The window:** the Event's details (`src/lib/EventDetails.svelte`) get the History button back, for read-only Events too. No line has an Undo or a "restore" (ADR 0020, "Consequences").
- **Untrusted content:** old titles, descriptions and Locations are stored fields, shown as text only.

Spec: US-148; "Calendar History"; "Untrusted content". ADRs 0018 ("An Event's History"), 0020 ("Consequences"). Layout: "By phase", P2, 184.

**Blocked by:** 182

**Status:** done

**Effort:** S

**Switched-off tests:** turns on and rewrites the test 182 switched off with "until ticket 184": `src/App.events.test.ts`'s "the details offer History, Edit, Delete and Close as icons with tooltips, ✕ focused". The review of 182 turned the two read-only tests back on without History ("an Event of a Read-only Calendar can’t be edited or deleted", "an Event with guests can’t be edited or deleted, and says where to edit it"): this ticket puts `'History'` back into their expected buttons and "has its History" into their names. The core's `event_history` tests were deleted in 182 with `core/tests/change_journal_list.rs`, as they called the removed `Core::event_history`; this ticket's first three boxes ask for their replacements, and the old ones are at `git show 5b7e772:core/tests/change_journal_list.rs` for the cases they covered (`lists_its_journal_event_modifications_newest_first_and_no_other_events`, `of_a_recurring_event_has_its_exceptions`; `an_undo_from_the_history_…` doesn't carry over, as the History has no undo), though they listed Journal Event Modifications, not Event Versions.

- [x] The core returns an Event's versions with time and origin, for a single Event, a Recurring Event and an Exception
- [x] A delete followed by an Undo shows as "deleted" and then the version again; an edit back by hand and an Undo each show a line
- [x] A version from an Incoming Sync reads "changes from the server"
- [x] The details show the History for writable and read-only Events, with no way to undo from it
- [x] Core tests through the core interface; a component test on the fake core; the tests above on again

## Comments
- 2026-12-12: Started from commit 1ff63a0.
- 2026-12-12: Done.
  - **Decision, for review:** the History reads the Event Versions of the key's Calendar only (Calendar, UID, recurrence ID), so an Event moved between Calendars starts its History in the target with an "appeared" line, made by "Moved to another calendar". Strongest con: the versions from before the move aren't shown in the Event's new Calendar.
  - **Decision, for review:** a Recurring Event's History (also opened from any of its Occurrences) lists its own versions only, not its Exceptions'; an Exception's lists its own and then the Recurring Event's from before the Exception existed, marked "All occurrences". Strongest con: a change made to one Occurrence doesn't show in the series' History; 5b7e772's `of_a_recurring_event_has_its_exceptions` did list them.
  - **Decision, for review:** a line names the Field Groups that changed, as their old and new values: Times as the shown times with repeat and excluded dates, Title, Location and Description as plain text; Unimplemented Fields aren't named (186). Strongest con: a change only to a pinned zone or to a rule FreeCal can't show reads as a Times line whose two values look alike.
  - **Decision, for review:** a version that comes after none (created, back after a delete, or an Exception's first) reads "appeared" with its title, not diffed. Strongest con: an Exception's first line doesn't say what it changed from the Recurring Event.
  - **Decision, for review:** old Locations and descriptions show as plain text, without their links. Strongest con: a link in an old description can't be opened from the History.
  - **Decision, for review:** zero-length Event Versions (begin = end) are left out, for 189 to show the Server Event Merge; a version whose beginning Snapshot was dropped only serves as the "before" of the next line, for 185 to add "since before". Strongest con: until 185, the oldest kept version isn't shown on a line of its own.
  - New terms (code only): `EventHistoryLine`, `EventHistoryChange`, `FieldGroupChange`, `ScheduleShown` (core interface types, `history/event_history.rs`); `KeyVersion` and `Store::key_versions`, `stored_snapshot`/`SNAPSHOT` (`store/sql/mod.rs`); `EventVersionContent::changed_groups` (`comparison/mod.rs`); `originText`, `fieldGroupChangeTexts` (`src/lib/historyTexts.ts`).
  - Switched-off tests turned on: "the details offer History, Edit, Delete and Close as icons with tooltips, ✕ focused" (unchanged; it passed as written); `'History'` is back in the two read-only tests, now "… and has its History" and "… has its History, and says where to edit it". None switched off.
  - The core tests were written before the code but not run red first.
  - Conformance Breaches: none (the History only reads the Local Store).
