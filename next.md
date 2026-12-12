# Next: decide ticket 184's decisions for review

State on 2026-12-12: ticket 184, "An Event's History in its details", is
implemented and committed (`48520d2`, branch
`explore/unknown-fields-and-change-journal`), with **Status: done**. The
pre-commit hook passed: lint, typecheck, 488 frontend tests, clippy,
cargo doc, full `cargo test`. The six decisions below were taken by the
agent while you were away and wait for your answer. They are also listed in
the ticket's last comment (`.scratch/freecal-v1/issues/184-event-history-in-its-details.md`).

**All six decided on 2026-12-12** (answers under each; changes committed).
What's left: approve the new terms, then run `/code-review-redesign 184`.

After deciding: change what you overrule (each decision names where), record
the answers in the ticket comment, then run `/code-review-redesign 184` in
a fresh session. Delete this file once it is done.

## What was built

- **Core:** `Core::event_history` takes a Combined Event Key and returns
  the Event's History lines, newest first (`core/src/lib.rs`,
  `core/src/history/event_history.rs:114`). A line (`EventHistoryLine`)
  holds when its Snapshot was made, the Snapshot's origin, whether it is a
  line of the Recurring Event shown in an Exception's History
  (`of_recurring_event`), and its change (`EventHistoryChange`): appeared
  (with title), deleted, or changed Field Groups with old and new values
  (`FieldGroupChange`: Times, Title, Location, Description).
  - Lines come one per Snapshot that began or ended a version of the key
    (`lines_of`, `event_history.rs:141`).
  - The versions are read by `Store::key_versions`
    (`core/src/store/sql/mod.rs:527`): the Event Versions with this
    Calendar, UID and recurrence ID, each with the Snapshots it began and
    ended with (`KeyVersion`).
  - Field Groups are compared by `EventVersionContent::changed_groups`
    (`core/src/comparison/mod.rs:67`).
  - A key with no stored version is refused with `EventNotFound`.
- **Shell and frontend core:** Tauri command `event_history`
  (`src-tauri/src/main.rs`); `eventHistory` in `src/core/CoreApi.ts`,
  `tauriCore.ts`, `src/test/fakeCore.ts`.
- **Window:** the History icon is back in the Event details, for read-only
  Events too (`src/lib/EventDetails.svelte`). It toggles a list: time,
  origin in words ("Created", "Changed", "Moved", "Moved to another
  calendar", "Deleted", "Imported", "Undone", "Changes from the server"),
  "All occurrences" on the Recurring Event's lines, then the change as
  "old → new" per Field Group. Reading and failure states; no undo; it
  re-reads when the Event changes. Wording in `src/lib/historyTexts.ts`
  (for ticket 207 to reuse) and `history.*` keys in `src/i18n/en.ts`.
- **Tests:** 7 core tests through the core interface
  (`core/tests/event_history.rs`); component tests in
  `src/App.events.test.ts` ("History lists the Event’s versions newest
  first, old values as text, with no undo", "History says when it
  couldn’t be read"). The core tests were written before the code but not
  run red first.
- **Switched-off tests:** "the details offer History, Edit, Delete and
  Close as icons with tooltips, ✕ focused" is on again (passed unchanged);
  the two read-only tests expect `'History'` again and are named "… and
  has its History" / "… has its History, and says where to edit it". None
  switched off.
- **Layout plan:** 184 ticked in `.scratch/freecal-v1/redesign-layout.md`,
  with a "(changed in ticket 184: …)" note for `Store::key_versions`,
  `changed_groups` and `rule::repeat_of` becoming `pub(crate)`.
- **Conformance Breaches:** none (the History only reads the Local Store).

## Decisions for review

Each: what was decided, its strongest con, the alternative, and what
changing it would touch.

### 1. The History is of the key's Calendar only

**Decided:** the History reads the Event Versions with the key's Calendar,
UID and recurrence ID. An Event moved between Calendars starts its History
in the target Calendar with an "appeared" line whose origin is "Moved to
another calendar".

**Strongest con:** versions from before the move aren't shown in the
Event's new Calendar.

**Alternative:** follow the move back: find the Snapshot that began the
first version in this Calendar; if its origin is a move between Calendars,
also read the versions that Snapshot ended in the other Calendar, and go on
from there. Note a move can also change UIDs (`core/tests/undo.rs`: "A move
is one Event, whatever its UIDs"), so following by UID alone isn't enough;
it would have to follow by Snapshot.

**Touches:** `event_history` and `Store::key_versions` (a read by Snapshot),
a core test for a move.

**Answer (2026-12-12): kept.** Changed: in the target Calendar the line
reads "Moved from another calendar" (`lineOriginText`,
`src/lib/historyTexts.ts`); done, in the ticket comment.

### 2. A Recurring Event's History doesn't list its Exceptions'

**Decided:** a Recurring Event's History (also what an Occurrence opens)
lists the Recurring Event's own versions only. An Exception's History lists
its own versions, then the Recurring Event's from before the Exception
existed, marked "All occurrences" (the ticket asked for this part).

**Strongest con:** a change made to one Occurrence doesn't appear in the
series' History. The old Change Journal test
`of_a_recurring_event_has_its_exceptions`
(`git show 5b7e772:core/tests/change_journal_list.rs`) did list them.

**Alternative:** a Recurring Event's History also lists its Exceptions'
lines, each marked with the Occurrence's date.

**Touches:** `event_history` (read all recurrence IDs of the UID),
`EventHistoryLine` (a field naming the Occurrence, so a generated-types
change), the window's line, tests.

**Answer (2026-12-12): kept**, with a note under a Recurring Event's
History, "Changes to single occurrences are in their own History."; done,
in the ticket comment.

### 3. Lines name changed Field Groups, with plain values

**Decided:** a changed line lists the Field Groups that differ, with old
and new value: Times shown as shown times + repeat + excluded dates
(`ScheduleShown`), Title, Location and Description as plain text.
Unimplemented Fields aren't named (ticket 186 adds "changed in fields
FreeCal doesn't show"; until then such a line reads "No change in what
FreeCal shows").

**Strongest con:** a change only to the pinned zone, or to a repeat rule
FreeCal can't show, reads as a Times line whose two values look alike.

**Alternative:** show the pinned zone in `ScheduleShown`, and for a rule
FreeCal can't show say "custom repeat changed" (the "custom" case already
reads as such through `describeRepeat`, but two different custom rules
look the same).

**Touches:** `ScheduleShown` (`event_history.rs`), `historyTexts.ts`.

**Answer (2026-12-12): kept**, with one rule instead of the alternative: a
Field Group whose two values read the same says "changed in details FreeCal
doesn’t show"; done, in the ticket comment.

### 4. A version after none reads "appeared", without a comparison

**Decided:** a version that follows no version (created, back after a
delete, an Exception's first) reads "appeared" with its title.

**Strongest con:** an Exception's first line doesn't say what it changed
from the Recurring Event.

**Alternative:** compare an Exception's first version with the Recurring
Event's version current at that Snapshot (moved to the Occurrence's
times), and show it as a changed line.

**Touches:** `lines_of`/`event_history`, a core test.

**Answer (2026-12-12): overruled**, the alternative taken; done, in the
ticket comment.

### 5. Old Locations and descriptions show as plain text, without links

**Decided:** the History shows the plain-text form; links can't be opened.

**Strongest con:** a link in an old description can't be opened from the
History.

**Alternative:** carry `StructuredText` in `FieldGroupChange` and show it
with `StructuredTextView`, as the details do (that view already treats it
as untrusted).

**Touches:** `FieldGroupChange` (generated types), `EventDetails.svelte`,
the component test.

**Answer (2026-12-12): kept**, with long values trimmed to the lines that
changed, old above new; done, in the ticket comment.

### 6. Zero-length versions and dropped Snapshots

**Decided:** Event Versions that began and ended with the same Snapshot
are left out (ticket 189 shows the Server Event Merge). A version whose
beginning Snapshot was dropped only serves as the "before" of the next
line (ticket 185 adds "since before <date>").

**Strongest con:** until 185, the oldest kept version has no line of its
own.

**Alternative:** none needed if 185 follows soon; otherwise a line "earlier
version" with no time.

**Touches:** `lines_of` only.

**Answer (2026-12-12): kept**; 185 closes the gap.

## New terms (code only), for approval

`EventHistoryLine`, `EventHistoryChange`, `FieldGroupChange`,
`ScheduleShown` (core interface types, `history/event_history.rs`);
`KeyVersion`, `Store::key_versions`, `stored_snapshot`/`SNAPSHOT`
(`store/sql/mod.rs`); `EventVersionContent::changed_groups`
(`comparison/mod.rs`); `originText`, `fieldGroupChangeTexts`
(`src/lib/historyTexts.ts`).

Added on review: `lineOriginText`, `FieldGroupChangeTexts`, `changedLines`
(`src/lib/historyTexts.ts`); `rule::occurrence_fields`
(`core/src/event/rule.rs`), `current_at` (`history/event_history.rs`).

## Tickets overview

`tickets.pdf` rebuilt: 219 tickets, 82 open, about 110 days left. Ready
tickets that unblock the most: 242 (unblocks 57), 185 (39), 211 (9).
