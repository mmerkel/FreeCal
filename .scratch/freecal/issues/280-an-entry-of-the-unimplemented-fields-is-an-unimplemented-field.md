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
- 2026-12-15: Review of c70196b..15e0928. No finding on what the code does; all three boxes hold.
  - Fixed: the layout plan's section on `UidOutcome` still named `entry_group`, and ticket 218's "Where" still said "entries" beside the paragraph 280 had reworded.
  - Fixed: four comments the rename left unclear or wrong: on the left-out test of a managed property held whole (without "whole" it also covered one holding only unknown parameters, which is written), on `kept_vtimezones`, in the writer's module comment, and on `UnimplementedField`, which is a node at the top of the tree only, as those below it are a `Property` or a `Component`.
  - Fixed: in the Event Comparison, `unimplemented` stood for one Field Group's share and for all groups' Unimplemented Fields; the latter is `unimplemented_fields` (`EntryVersionContent::forms`, `ByGroup::combination`).
  - Corrected: the comment above lists three further names and calls them two. The layout plan names the two other modules use; `unimplemented_fields_of` is private to the comparison.
  - Declined: renaming `fields`, an Event's managed fields, beside a tree's `fields()`, and `field` in `unimplemented_field_group`. `fields` is the name for `EventFields` everywhere, and the type or the `tree` before it tells them apart. Strongest con: a reader of one line alone can take one for the other.
  - Declined: the old "entry" in the other open tickets (9, 11, 12, 24, 71, 75, 186, 187, 198, 210, 213, 214, 242) and in the plan's lines on 242 and 214. This corrects the shorter list above. Each names the prefix or the tree beside it. Strongest con: the agent that builds one can copy the old word into the code.
  - Declined: `TODO.md` in the range, the user's own commit 04dd0ae.
  - Decision, for review: `GLOSSARY.md` calls "one node of" the tree an Unimplemented Field, but the code's type is a node at the top only. Proposed: "one node at its top". Strongest con: a longer definition for a difference only the code shows.
  - Decision, for review: **Managed Field** (approved in 220 without a place) is used by `ical/` and `comparison/` and isn't in `GLOSSARY.md`. Proposed: glossary, Internals: "One of the fields of an Event that FreeCal manages, such as the title, as opposed to an Unimplemented Field." Strongest con: "managed field" in lower case is all over the code and the ADRs, which would then have to follow.
  - Follow-up tickets: none. New terms: none.
  - Conformance Breaches: none
- 2026-12-15 (with the user): both decisions for review approved as proposed. `GLOSSARY.md` says "one node at its top" and has **Managed Field** (glossary, Internals). The code's comments, the ADRs, the spec and the layout plan write it with capitals, as a change of case alone; tickets keep the lower case, which means the same.
