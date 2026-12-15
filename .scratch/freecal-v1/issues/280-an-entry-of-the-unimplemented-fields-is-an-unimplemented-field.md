# 280: An entry of the Unimplemented Fields is an Unimplemented Field

**What to build:** "Entry" means an Event Entry (279), so one node of the tree of Unimplemented Fields is an **Unimplemented Field**. A rename and nothing else.

- **Rust:** `Entry` → `UnimplementedField`, `EntryValue` → `UnimplementedValue` (code only) in `core/src/unimplemented.rs`; `comparison::entry_group` → `unimplemented_field_group`; variables and comments in `ical/` and `comparison/`. The stored canonical form stays byte for byte.
- **Stays:** outside terms, such as the autostart's desktop entry and the files in a `.zip`, and Rust's own `Entry` of a map.

ADR 0017. Layout: "By phase", P2, 280.

**Blocked by:** 279

**Status:** ready-for-agent

**Effort:** M

- [ ] No type, function, variable or comment calls an Unimplemented Field an entry
- [ ] The stored form is unchanged: the tests of the canonical form pass with their expected texts untouched
- [ ] `GLOSSARY.md`, Unimplemented Fields: the note on ticket 280 is gone

## Comments

- 2026-12-15 (with the user): from the discussion of 277; names approved, glossary: Event Entry (short: Entry, where nothing else could be meant), Entry Version, Entry Version Span (short: Version Span), Unimplemented Field for one node of the tree. Strongest con: a ticket for wording alone.
- 2026-12-15 (with the user): approved, code only: `UnimplementedField`, `UnimplementedValue` and `unimplemented_field_group`.
