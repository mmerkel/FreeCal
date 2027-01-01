# 186: Entry Versions carry Unimplemented Fields: an Incoming Sync, an import and every edit keep them

**What to build:** 175's tree becomes part of every Entry Version (ADR 0017): stored, compared, undone and moved with the Event. Old ticket 149 (`git show design/snapshot-line:.scratch/freecal-v1/issues/149-unimplemented-fields-stored.md`) as written. The Sender still patches the Mirror's text until 187, so nothing changes on a server yet.

- **The column:** `entry_version.unimplemented` holds the tree's canonical form. It never crosses the core interface. The `SnapshotWriter` stores the whole Entry Version Content, so equality of Entry Versions (177) now includes the tree in the Local Store too: a change to the tree alone makes a new Entry Version and, from a server, an Incoming Sync Snapshot.
- **A CalDAV Incoming Sync** reads each resource through 175's reader and gives every Entry Version it writes its tree. Propagate, until 189, treats the tree as part of the Event it replaces; the First Sync, until 194, does the same.
- **An import** of an `.ics` file or a `.zip` reads through the same reader, so imported Events keep their alarms and other fields under `ical:` names, in a Local Calendar too.
- **An edit in FreeCal** carries the tree from the old Entry Version to the new one. For each managed field the edit changes, the entries under that property's name are dropped, as they described the old value: its unknown parameters (a title's `LANGUAGE`) and what the reader couldn't represent exactly (a second `DESCRIPTION`).
- **Floating times in the tree get the Pinned Zone** (decided 2027-01-01) where an edit gives a pinned Event's times their zone for good (ADR 0007, rule 4): a floating `RDATE`, and the floating `UNTIL` and `EXDATE`s of a rule FreeCal can't expand, keep their wall times and get the zone the Event was pinned to, also where the edit chooses another zone; an `UNTIL` becomes UTC. Times that have a zone stay as they are, and so does a value that doesn't read, with a Log line.
- **A new Exception,** made by changing one Occurrence, takes the Recurring Event's tree, so the changed Occurrence keeps its alarm. **"This and following events":** the new Recurring Event takes the original's tree. Since 242 the tree holds no calendar-level entries, so neither leaves anything out.
- **A move to another Calendar** carries the neutral entries and those with a prefix the target's Provider holds, and drops the rest: Local holds `ical:`, CalDAV `ical:` and `caldav:`. No move drops anything yet; the rule is still one function that asks the target's Provider for its prefixes, and a unit test gives it a `google:` entry and a Local target.
- **Undo** brings a tree back with its Entry Version, with no code of its own.
- **An Event's History** (184): a version that differs from the one before in the Unimplemented Fields alone reads "changed in fields FreeCal doesn't show"; their content isn't shown. Until 319, which shows them as the Field Group Comparison's rows do (decided with the user, 2026-12-25, in the review of 302).
- **Untrusted content:** the tree comes from files and servers; it is stored and compared, never interpreted beyond 175's reader.

Spec: US-148; "Local Store"; "Untrusted content"; "Moves across Accounts"; "Import/export". ADR 0017 ("What is in the tree", "Part of the version"). Layout: "Tables (end state)" (`entry_version.unimplemented`); "By ticket", 186.

**Blocked by:** 175, 184, 216, 238, 242

**Status:** done

**Effort:** M

**Version:** 0.1

- [x] The tree's column on `entry_version`; equality of Entry Versions includes it
- [x] An Incoming Sync and a First Sync fill it; a change on the server to an alarm alone makes an Incoming Sync Snapshot; an Undo of a change to the tree alone takes it back (reworded in the build, decision 1)
- [x] An import fills it
- [x] An edit carries the tree and drops the entries under the names of the fields it changed (unknown parameters, what the reader couldn't represent exactly), and only those
- [x] An edit of a pinned Event's time writes the floating `RDATE`, `UNTIL` and `EXDATE` of its tree in the Pinned Zone, and no other edit does; the text written from it conforms to RFC 5545
- [x] A new Exception and the new Recurring Event of "this and following events" have the original's tree
- [x] A move between CalDAV Calendars, into a Local Calendar and out of one carries the tree
- [x] An Event's History reads "changed in fields FreeCal doesn't show" for a change to the tree alone
- [x] A change made on a read that is no longer current is refused also where only Unimplemented Fields changed since (from 294): `a_change_to_unimplemented_fields_only_refuses_each_change` (`core/tests/stale_reads.rs`) is switched on
- [x] The tree isn't in any type of the core interface; the Store Check passes after every scenario
- [x] 216's Store Check also reads each Entry Version's tree: it deserialises, is already in canonical form, holds a whole entry of a managed property only where 238's Property Rules column allows it, and holds no `ical:VCALENDAR` entry (242); a test breaks each by hand and sees it reported
- [x] `GLOSSARY.md` follows (Entry Version: Unimplemented Fields stored)

## Comments

- 2026-11-30 (from the discussion of 235): when an edit gives a pinned Event its zone (ADR 0007, rule 4), `DTSTART` is written with a `TZID`, but floating times in tree entries under other names stay floating: an `RDATE` (until 73), and an `RRULE` FreeCal can't expand, with its floating `UNTIL` and the `EXDATE`s kept beside it. RFC 5545 then no longer holds: an `UNTIL` must be UTC when the start has a zone, and `RDATE` and `EXDATE` should match the start's type. Decide here whether the edit drops, rewrites in the Pinned Zone, or keeps such entries (and says so). Not reproduced in a test.
- 2026-12-02 (with the user): the calendar level is no longer kept (242, ADR 0017 amended), so a new Exception and "this and following events" take the tree whole, and the Store Check of the tree also finds an `ical:VCALENDAR` entry.
- 2026-12-31 (session 3 of the 0.1 plan): took over the one open case of 294.
- 2027-01-01, the user, on the question of 2026-11-30: such entries are rewritten in the Pinned Zone. Alternatives: keeping them (invalid text, a Conformance Breach), dropping them (lost on the server). Strongest con, accepted: code for a rare case, and the first place where FreeCal changes Unimplemented Fields rather than carries or drops them; 73 and 249 replace it.
- 2027-01-01 (build): Started from commit fd33171.
- 2027-01-01 (built by `/implement-ticket` in a `/run-part` run, the user not in the loop):
  - Built: each Entry Version stores its Unimplemented Fields (`entry_version.unimplemented`, in the canonical form), and every read, comparison and write of a whole version includes them. What an edit does to them is one module, `core/src/event/carry/`, used by single edits and scope edits alike. Tests: `core/tests/unimplemented_fields.rs` (sync, import, edits, scopes, moves), `carry/tests.rs` (the rules, and the text written read back), the Store Check's in `core/src/store/check.rs`, the History's in `core/tests/event_history.rs` and `src/App.events.test.ts`.
  - Builds on: none.
  - 1, decision, for review: the box on the sync asked for "an Undo of that Snapshot". Nothing in 0.1 undoes an Incoming Sync Snapshot: Ctrl+Z passes over it, and the Store Check refuses such an Undo (ADR 0020; found by trying it). The box is reworded, and the test takes back an import's update of the tree alone, with the same code. The sync's own is Revert Change, ticket 314 (0.3), which has a note. Alternative: keep the box open until 314. Con: a box changed by its builder.
  - 2, decision, for review: the excluded dates count as changed when the Repeat Rule comes or goes. So a new Exception has the Recurring Event's tree without its `RRULE` and `EXDATE` entries, though the ticket says "whole"; an `RDATE` stays. Alternative: whole. Con of the choice: a departure from the text; of the alternative: an Exception written with an `EXDATE` or parameters of a rule it doesn't have.
  - 3, decision, for review: a recurrence ID that only takes another form, as its series changes its times, drops nothing; an Exception that becomes a single Event drops its `RECURRENCE-ID` entries. Con: unknown parameters of the old form stay on the new one.
  - 4, decision, for review: a kept `VTIMEZONE` goes once no remaining entry uses its `TZID`. Alternative: keep it. Con: a drop the ticket doesn't name.
  - 5, decision, for review: a pinned Event changed to all-day has its floating times rewritten too, as its time was changed. Alternative: leave them. Con: an `RDATE` with a time beside an all-day start, as before the change.
  - 6, decision, for review: an `RDATE` or `EXDATE` that mixes UTC and floating values becomes two properties, as a `TZID` may not stand on a UTC value. Con: more entries than were received.
  - 7, decision, for review: the rule which prefixes a Calendar holds is asked for every Event new to a Calendar, by a move, an import or a sync. Alternative: moves alone. Con: a reader's mistake in the prefix would be dropped there without a word.
  - 8, decision, for review: a rule kept whole because FreeCal couldn't expand it, which it can at the edited times, or whose Exception becomes a single Event, is dropped with its `EXDATE`s, so that no Event has two rules. Alternative: take it over as the Event's rule. Con: the rule is lost by an edit of the time.
  - 9, decision, for review: an Event's History shows the line "Other: changed in fields FreeCal doesn't show"; a change to an unknown parameter of a title alone reads under the title, "changed in details FreeCal doesn't show". Con: two similar texts until 319.
  - 10, decision, for review: an Exception that differs from its Occurrence in the tree alone counts as having no values of its own, and goes where such Exceptions go. Alternative: it stays. Con: an alarm changed by another client for one Occurrence is lost with it, and the user isn't told.
  - 11, decision, for review: for "this and following events", only what the user changed drops entries, not what the split itself changes, as the count of the rule. Con: a parameter of the rule stays on both halves.
  - 12, decision, for review: the tree is kept beside the fields, not in them (`EntryVersionContent`), so that the calendar's view reads no tree. Con: two readers of a version, one with the tree, one without.
  - 13, decision, for review: an Exception pinned to a zone that follows its series to another time is no longer pinned (ADR 0007, rule 4), and its floating times are rewritten as well. It kept the mark before. Con: a change beyond the tree.
  - 14, open: an edited description keeps its `X-ALT-DESC`; the drop is 218's.
  - `caldav_sync.rs`, `is_not_blocked_by_a_sync_that_changed_only_the_object`, now changes a calendar-level property: an unknown property inside the Event is a change of the Event since this ticket, and so blocks an Undo.
  - Switched-off tests: `a_change_to_unimplemented_fields_only_refuses_each_change` is on; none off. Layout plan: amended in "By ticket", 186 (`event/carry/`).
  - New terms, all code only: `carry` (new term), the module of what an edit does to the Unimplemented Fields; `EntryVersionContent::edited` (new term), a version's content after an edit, its tree carried; `UnimplementedFields::fitting` (new term), the tree without what no longer fits the fields; `given_zone` (new term), the tree with its floating times in the Pinned Zone; `held_by` (new term), the tree with only the prefixes a Provider holds; `Reshape.was` (new term), what the user's change started from; `FieldGroupChange::Unimplemented` (new term), the History's line of decision 9; `managed_whole_only_where_kept` and `no_calendar_level` (new terms), two invariants of the Store Check.
  - Conformance Breaches: none.
