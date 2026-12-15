# 279: Event Entry and Entry Version in the code

**What to build:** The code follows the glossary's names, decided on 2026-12-15: an **Event Entry** is one single Event, Recurring Event without its Exceptions, or Exception; an **Entry Version** is its content at one moment. A rename and nothing else: no behaviour changes.

- **Tables, columns and views:** `event` → `event_entry`, `event_version` → `entry_version`, `current_event_version` → `current_entry_version`, with their indexes and triggers; a column that refers to one of them has its name. No migration for old data: no real Local Store exists.
- **Rust:** `EventId` → `EventEntryId`, `EventVersionId` → `EntryVersionId`, `EventVersionContent`, `EventVersionColumns`, `EVENT_VERSIONS` and the functions named after them. `EventFields`, `StoredEvent` and `CombinedEventKey` keep their names: they hold content or a key, not an identity.
- **Comments and test names:** Event Version → Entry Version everywhere; Event → Event Entry only where the difference from a whole Recurring Event matters.
- **Do it with a script** that asserts its counts, then read the diff of `store/schema.rs` and `history/` only. The Unimplemented Fields' `Entry` is 280's.

Spec: "Calendar History". ADR 0023. Layout: "By phase", P2, 279.

**Blocked by:** 270

**Status:** done

**Effort:** M

- [x] No `event_version`, `EventVersion`, `EventId` or Event Version is left in `core/`, `src/` and `src-tauri/`
- [x] The table `event` is `event_entry`; the Store Check and the tests follow
- [x] Every existing test passes, changed only in names; the generated types are regenerated if they change
- [x] `GLOSSARY.md`, Internals: the sentence on the names until ticket 279 is gone

## Comments

- 2026-12-15 (with the user): from the discussion of 277; names approved, glossary: Event Entry (short: Entry, where nothing else could be meant), Entry Version, Entry Version Span (short: Version Span), Unimplemented Field for one node of the tree.
- 2026-12-15: Started from commit e18a7036463e901496084d999f190909fbe7e285.
  - Built with a script that asserted its counts, and the diff of `store/`, `history/` and the test support read. The functions on one Event Entry are named after it: `event_entry_of`, `insert_event_entry`, `conform_event_entry`; so are the fields holding its ID or row (`UidEvent::event_entry`, `EventRows::event_entry`). `core/tests/event_versions.rs` is `core/tests/entry_versions.rs`. The calendar-history prototype in `core/prototypes/` says Entry Version too.
  - A Local Store Malfunction's message and the Store Check's findings name the table, so they say `event_entry 12` and `entry_version 4` now. The triggers' messages say Entry Version.
  - Departure: the index on the column `event_entry` is `entry_version_event_entry`, not `entry_version_event`, so that it has its column's name as the others do; the layout plan follows.
  - Comments that cite ADR 0023's section use its present heading. Those citing ADR 0018, "Event Versions" and "Zero-length Event Versions", were renamed with the rest; ADR 0018 had no section of either name before this ticket, so these citations were already out of date.
  - Switched-off tests: none turned off or on. New terms: none. Decisions for review: none.
  - Conformance Breaches: none
