# 279: Event Entry and Entry Version in the code

**What to build:** The code follows the glossary's names, decided on 2026-12-15: an **Event Entry** is one single Event, Recurring Event without its Exceptions, or Exception; an **Entry Version** is its content at one moment. A rename and nothing else: no behaviour changes.

- **Tables, columns and views:** `event` → `event_entry`, `event_version` → `entry_version`, `current_event_version` → `current_entry_version`, with their indexes and triggers; a column that refers to one of them has its name. No migration for old data: no real Local Store exists.
- **Rust:** `EventId` → `EventEntryId`, `EventVersionId` → `EntryVersionId`, `EventVersionContent`, `EventVersionColumns`, `EVENT_VERSIONS` and the functions named after them. `EventFields`, `StoredEvent` and `CombinedEventKey` keep their names: they hold content or a key, not an identity.
- **Comments and test names:** Event Version → Entry Version everywhere; Event → Event Entry only where the difference from a whole Recurring Event matters.
- **Do it with a script** that asserts its counts, then read the diff of `store/schema.rs` and `history/` only. The Unimplemented Fields' `Entry` is 280's.

Spec: "Calendar History". ADR 0023. Layout: "By phase", P2, 279.

**Blocked by:** 270

**Status:** ready-for-agent

**Effort:** M

- [ ] No `event_version`, `EventVersion`, `EventId` or Event Version is left in `core/`, `src/` and `src-tauri/`
- [ ] The table `event` is `event_entry`; the Store Check and the tests follow
- [ ] Every existing test passes, changed only in names; the generated types are regenerated if they change
- [ ] `GLOSSARY.md`, Internals: the sentence on the names until ticket 279 is gone

## Comments

- 2026-12-15 (with the user): from the discussion of 277; names approved, glossary: Event Entry (short: Entry, where nothing else could be meant), Entry Version, Entry Version Span (short: Version Span), Unimplemented Field for one node of the tree.
