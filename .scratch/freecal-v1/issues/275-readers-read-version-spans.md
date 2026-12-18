# 275: Undo, redo and An Event's History read Version Spans

**What to build:** The readers of the past on 272's Version Spans (ADR 0023, "Event Entries, Entry Versions and Version Spans", "An Event's History"; ADR 0020): what an Undo takes back is the Entry Versions whose Version Spans end with its Snapshot, redo and `taken_back` read the same, and An Event's History is one line per Version Span. The tests 272 switched off are switched on again. Then the grid's read is measured, also against the option the review of the design rejected. Nothing changes for the user: Undo, redo and An Event's History work again as before 272. Split from 272 on 2026-12-13, after the review of the design.

- **Undo and redo** (`history/undo.rs`, `history/versions.rs`): what a Snapshot left behind and what it brought are read from the Version Spans that end and begin with it. An Undo still writes a new Entry Version with each Version Span until 273.
- **An Event's History** (`EventHistoryLine`, `history/event_history.rs`): one line per Version Span, in the order of their `begin`.
- **`made_by` on `Event`** (approved 2026-12-13, in the fifth P2 `/simplify`): the interface type `Event` gains `made_by`, the Snapshot that made the Event as it is now, read from the `begin` of its open Version Span (`end` NULL); empty where that Snapshot was dropped. Nothing new in the Local Store. A shown History in an Event's details (`src/lib/EventDetails.svelte`) is read again only when `made_by` changed, not on every Signal that reads the open Event again. A Snapshot and not the Entry Version, because after 273 an Undo brings back the same Entry Version, so A → B → A between two reads would look unchanged. Strongest con, accepted: `Event` carries a Snapshot ID only the History uses for now.
- **Switched on again:** every test with `until ticket 275` in its note, rewritten only where it names the old columns.
- **The grid's read, measured:** run 274's benchmark and note the numbers in 223, beside those from before 270. Then, as a throwaway change that isn't committed, add `event.user_version`, written by a trigger on the Version Spans, and read `current_entry_version` through it (option C of the review: "A copy of the user's mark on the Event's row" in ADR 0023's Considered Options); run the benchmark again, its import too, and note both sets of numbers in 223, with the commit and the machine. If the copy makes the read after an edit more than 20% faster and that read takes more than 50 ms without it, say so in 223 for the user to reopen the choice; otherwise the Version Spans alone stay.
- **Code comments** naming ADR 0018 in the code 272 and this ticket touch name ADR 0023.

Spec: "Calendar History"; "Local Store". ADRs 0020 ("An Undo"), 0023 ("Event Entries, Entry Versions and Version Spans", "An Event's History"). Layout: "Tables (end state)"; "By phase", P2, 275.

**Blocked by:** 272

**Status:** ready-for-agent

**Effort:** M

- [ ] Undo, redo and `taken_back` read the Version Spans; An Event's History one line per Version Span
- [ ] No test notes `until ticket 275`; the tests of 178 to 184 pass
- [ ] `Event.made_by` from the open Version Span's `begin`; a shown History is read again only when it changed
- [ ] 274's benchmark run on the Version Spans and on the throwaway `event.user_version`; both sets of numbers in 223, with the verdict
- [ ] The readers of the past read Version Spans through one shape, a view or a constant like 270's `ENTRY_VERSIONS` subquery (`store/sql/mod.rs`), chosen here and named in the report (270's decision 4, accepted 2026-12-13)
- [ ] `core/tests/undo.rs`'s `leaves_out_its_zero_length_entry_versions`, which arranges a zero-length Entry Version that 272 made impossible, is rewritten as a version taken in without a Version Span, or deleted (272's review, 2026-12-18)
