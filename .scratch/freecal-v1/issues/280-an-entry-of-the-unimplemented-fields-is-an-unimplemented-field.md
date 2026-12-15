# 280: An entry of the Unimplemented Fields is an Unimplemented Field

**What to build:** "Entry" means an Event Entry (279), so one node of the tree of Unimplemented Fields is an **Unimplemented Field**. A rename and nothing else.

- **Rust:** `Entry` → `UnimplementedField`, `EntryValue` → `UnimplementedValue` (code only) in `core/src/unimplemented.rs`; `comparison::entry_group` → `unimplemented_field_group`; variables and comments in `ical/` and `comparison/`. The stored canonical form stays byte for byte.
- **Stays:** outside terms, such as the autostart's desktop entry and the files in a `.zip`, and Rust's own `Entry` of a map.

ADR 0017. Layout: "By phase", P2, 280.

**Blocked by:** 279

**Status:** done

**Effort:** M

- [x] No type, function, variable or comment calls an Unimplemented Field an entry
- [x] The stored form is unchanged: the tests of the canonical form pass with their expected texts untouched
- [x] `GLOSSARY.md`, Unimplemented Fields: the note on ticket 280 is gone

## Comments

- 2026-12-15 (with the user): from the discussion of 277; names approved, glossary: Event Entry (short: Entry, where nothing else could be meant), Entry Version, Entry Version Span (short: Version Span), Unimplemented Field for one node of the tree. Strongest con: a ticket for wording alone.
- 2026-12-15 (with the user): approved, code only: `UnimplementedField`, `UnimplementedValue` and `unimplemented_field_group`.
- 2026-12-15: Started from commit c70196b6117408ce49732c3e5d1a3bafff6b64a6.
  - Built with a script that asserted its counts; the leftovers of `entry` in `unimplemented.rs`, `ical/` and `comparison/` are Rust's own map entries.
  - What was named after `Entry` follows: `UnimplementedFields::entries` is `fields`, `PropertyRule::of_entry` is `of_unimplemented_field`, and the comparison's `entries_of` is `unimplemented_fields_of`. Strongest con: in `ical/` and `comparison/` a plain `field` also stands for a Managed Field (`PropertyRule::field`), so comments there say which one they mean.
  - The Log text of a Left Out value the reader never puts there (`LeftOut::Misplaced`) says "an Unimplemented Field where the reader never puts it".
  - The stored form: serde writes the names of fields and variants (`name`, `value`, `property`, `parameters`, `component`), not of types, and none of them changed. The stored text in `the_stored_form_reads_back_canonical` is untouched and reads back. No test pins the whole text `canonical` writes.
  - Ticket 218 (open) names `unimplemented_field_group`. Other open tickets on the Unimplemented Fields, such as 186, 210, 214 and 242, still say "entry" for one; no box here asks for them, so they were left.
  - Older ticket comments and the titles of struck lines in `conformance.md` keep the old word, as history.
  - Departures from the layout plan: the two further names above, added to its line.
  - Switched-off tests: none turned off or on. New terms: none. Decisions for review: none.
  - Conformance Breaches: none
