# 312: Ctrl+Z and redo by `undoes`

**What to build:** From the Undo and Divergence decisions (2026-12-23 and 2026-12-24, `.scratch/freecal/later/undo-and-conflicts-decisions.md`), after 329. **Reduced for 0.1** (`release-0.1.md`, ADR 0027): each Undo or redo records the one step it took back; whether it may be taken back is 329's rule. What is taken back is recorded on the Undo or redo, and Ctrl+Z and redo find their step by scanning the line (ADR 0020, "An Undo", "A redo", "What is taken back is recorded by `undoes`", "Ctrl+Z and redo scan the line", "Snapshots only in Read-only Calendars aren't in the list").

- **The line:** every Snapshot that isn't an Incoming Sync Snapshot, newest ID first, by `snapshot.id`, not `made_at`. Undos are back steps, actions and redos forward steps.
- **Origin `redo`**, recorded, not recognised by its shape. Ctrl+Z takes back the newest forward step that no Snapshot names in `undoes`; redo the newest Undo that none names, if no action is newer. Ctrl+Z right after a redo is its exact inverse.
- **`undoes`** (ADR 0023): on an Undo or a redo, nullable, `UNIQUE`, a foreign key with `ON DELETE SET NULL`. The Store Check holds that the one named is older, an Undo names an action or a redo, a redo an Undo, and only those two name one. `CHECK ((origin = 'undo') = (undoes IS NOT NULL))` and its trigger (`core/src/store/schema.rs:208`, :213) follow.
- **Not candidates:** Snapshots only in Read-only Calendars (Undos likewise for redo), by the Events' current Calendar; back in their place once the mark is removed. A Snapshot partly there is a candidate, and blocked (329). A blocked step stays the next one, for Ctrl+Z and for redo.
- **No empty Undo in 0.1:** a step that isn't blocked changes something when taken back, as every Event is as the step left it. The Snapshot Writer's "no Snapshot for no change" stays without an exception; the empty Undo comes with the merge (313).
- **Go,** as far as 329 left them: `passes_over` (`core/src/history/undo.rs`) for Events changed since and the loop in `first_to_take_back`, the walk's jump, "in effect" on the Ctrl+Z path (`taken_back`, `in_effect`, `in_effect_somewhere`, `Store::undo_uids`), and `snapshot.undo_over_later_change` with its `CHECK` (`core/src/store/schema.rs`).
- **Comments** in `undo.rs`, `lib.rs` (`Core::undo`, `Core::redo`) and `schema.rs` citing "in effect", "Redo" or "Limited to one Event" point to ADR 0020's new sections.

Spec: US-146; "Calendar History". ADRs 0020, 0023. Layout: "Tables (end state)" (`snapshot`); "By ticket", 312.

**Blocked by:** 329

**Status:** done

**Effort:** M

**Version:** 0.1

- [x] Ctrl+Z and redo by the scan: undo, redo, undo again, an action ending redo, Ctrl+Z after a redo its inverse (tests through the core interface)
- [x] Order by Snapshot ID: a clock set back doesn't reorder the line
- [x] Origin `redo`; `undoes` `UNIQUE` with `ON DELETE SET NULL`; the Store Check's rules, each with a test that breaks it
- [x] A Snapshot only in a Read-only Calendar isn't reached, and is again once the mark is removed
- [x] A blocked step stays the next one for Ctrl+Z and for redo; removing a Calendar, the one thing that deletes Snapshots in 0.1, leaves a line the Store Check passes and Ctrl+Z works on
- [x] `passes_over`, the "in effect" functions, `Store::undo_uids` and `undo_over_later_change` gone; comments point to ADR 0020's new sections

## Comments

- 2026-12-31 (session 3 of the 0.1 plan): reduced, and blocked by 329 in place of 306. The empty Undo moved to 313. Strongest con of keeping `ON DELETE SET NULL`, which 0.1 needs only when a Calendar is removed: a rule in the schema for a drop that comes in 0.3; without it 185 would need a migration.
- 2026-12-31 (329): the order by Snapshot ID is done already, for Ctrl+Z and redo (329, decision 1), with tests for a clock set back; `first_to_take_back` and `passes_over` are gone. Left here: "in effect" and the walk, `Store::undo_uids`, `undo_over_later_change` (always 0 since 329), and the origin `redo`.
- 2026-12-31: Started from commit b5ae78a5bd63ece9cd56407ec8eafc9756e91022.
  - Builds on: 329, decision 1 (the order by Snapshot ID); 329, decision 2 (a move with a removed Calendar is blocked) and 3 (which reason is told), kept as they are; 329, decision 6 (the column `undo_over_later_change`, dropped here).
  - Built: each Undo and each redo records in `undoes` the one Snapshot it took back, and a redo has the origin `redo`. Ctrl+Z and redo scan the Undo History (`UndoHistory`, `core/src/history/undo.rs`): Ctrl+Z takes back the newest action, import or redo that no Snapshot names, redo the newest Undo that none names and that comes after the user's newest change. Ctrl+Z right after a redo takes back that redo, not the change again. "In effect" and its functions, `Store::undo_uids` and `undo_over_later_change` are gone.
  - Tests: `core/tests/undo.rs` through the core interface: `ctrl_z_and_redo_each_take_back_the_one_before`, `removing_a_calendar_leaves_a_line_to_go_on_with`, `redo_stops_at_an_undo_of_a_dropped_snapshot`, beside those of 329 for a clock set back, Read-only Calendars and blocked steps; the Store Check's rules in `core/src/store/check.rs`, the schema's in `core/src/store/schema.rs`.
  - 1, decision, for review: where the Snapshot an Undo or redo took back was dropped, Ctrl+Z or redo that reaches it finds nothing to take back, already now (ADR 0020, "An Undo"). Alternative: leave it to 185. Con: nothing in 0.1 leads there, as removing a Calendar removes an Undo along with what it took back; the test drops the Snapshot by hand.
  - 2, decision, for review: "the Events' current Calendar" is the Calendar of the Event Entries the step changed, as in 329. Alternative: follow an Event the server moved to another Calendar. Con: such an Event counts in its old Calendar, which a literal reading of the ADR wouldn't have.
  - 3, decision, for review: the Local Store refuses to make an Undo or redo that names no Snapshot, by a trigger, as the `CHECK` has to allow an emptied `undoes`. Alternative: leave it to the code. Con: one more trigger than the ticket names.
  - 4, decision, for review: texts the ticket doesn't give: an Event's History says "Redone" for a redo (until now "Undone"), and the toast "what was redone at <time>" where the change itself is no longer in the line. Alternative: leave both to 317. Con: 317 may word them again.
  - 5, decision, for review: an action only in a Read-only Calendar still ends redo, as in 329. Alternative: leave it out there too, as Ctrl+Z does. Con: redo then says there is nothing to redo because of a change Ctrl+Z passes over.
  - No test is switched off or on. No departure from the layout plan.
  - New terms (code only): **is_forward_step** (new term), whether Ctrl+Z may take a Snapshot of this origin back (`SnapshotOrigin`, `core/src/history/mod.rs`); **undo_names_a_snapshot_when_made** (new term), the trigger of decision 3; **undo_names_an_action_or_a_redo** and **redo_names_an_undo** (new terms), two rules of the Store Check. `UndoHistory` is named after the glossary's Undo History; `Undos` is gone.
  - Conformance Breaches: none.
- 2026-12-31: Review of b5ae78a..30e1d16.
  - Fixed: an Undo or redo whose taken-back Snapshot was dropped ended Ctrl+Z and redo even where it is only in a Read-only Calendar, so isn't in the list (ADR 0020, "Snapshots only in Read-only Calendars aren't in the list"); it is passed over now, until the mark goes (`take_back_next`, `core/src/history/undo.rs`; test `redo_passes_over_an_undo_of_a_dropped_snapshot_too`, red first). Belongs to decision 1; nothing in 0.1 leads there.
  - Fixed: tests that were missing: `ctrl_z_stops_at_a_redo_of_a_dropped_undo` (decision 1 for Ctrl+Z), `a_change_only_in_a_read_only_calendar_still_ends_redo` (decision 5 as built).
  - Fixed: comments that said only an Undo does what a redo does too, in `store/mod.rs`, `guests.rs`, `event/mod.rs`, `history/mod.rs`, `history/undo.rs` and the tests' `guests.rs` and `support/mod.rs`; the trigger's comment in `schema.rs` claimed that `undoes` is empty only once the Snapshot named is gone, which nothing enforces.
  - Fixed: `down_the_undos` is `down_by_undoes`, as it walks redos too.
  - Fixed: the layout plan's row for `snapshot` names the trigger of decision 3, so there is one departure. Tickets 185 and 244 no longer name what went here.
  - Declined: renaming the trigger `undo_names_a_snapshot_when_made`, which covers redos: `undo_takes_back_an_older_snapshot` covers both as well. Con: `undo_names_an_action_or_a_redo` beside them is on Undos alone.
  - Declined: tying `is_forward_step` to the Store Check's list of origins an Undo may name. Con: ticket 11's origin has to be added in both; forgotten in the Store Check, it is reported at the first Undo of a restore.
  - Declined: a method on `SnapshotOrigin` for "an Undo or a redo" in `read_only.rs`: used once. Con: one more place that asks for the kind of origin outside the type.
  - 6, decision, for review: ADR 0023's list of what holds `undoes` (the `CHECK`, `UNIQUE`, the rest the Store Check's) lacks the trigger of decision 3; the ADR is left as it is until 3 is approved. Alternative: amend it now. Con of waiting: the ADR and the schema differ meanwhile.
  - Decision 5, a second look: read literally, ADR 0020 says the other thing, as a Snapshot not in the list can't end redo. Example: undo in Home, edit in Work, mark Work read-only: redo finds nothing. Left as built and in 329, for the user to choose; the change is one condition in `redo_candidates`.
  - Follow-up: none as a ticket; a box in 185 for an Undo whose chain of `undoes` ends in a dropped Snapshot further down.
  - Stop test: no decision stops the run and none is a near miss. Of part A, 331 and 243 build on none of 1 to 6; 1 matters to 185 (0.3) alone, and 2 to 6 are each confined to one place.
  - New terms, beside those above: **forward step** and **back step** (new terms, glossary, Internals): a step of the Undo History that Ctrl+Z may take back (an action, an import, a redo), and an Undo, which redo may take back. ADR 0020 and this ticket use them; `GLOSSARY.md` has neither. `down_by_undoes` (new term, code only): a step, then the Snapshot it takes back, and so on down.
  - Conformance Breaches: none.
- 2026-12-31, the user, on decision 5: keep as built, an action only in a Read-only Calendar still ends redo. ADR 0020, "Ctrl+Z and redo scan the line", says so now. No code changes.
- 2027-01-01, the user, on decisions 1, 3, 4 and 6: OK as built. ADR 0023, "Who may write", now names the trigger. 2 is still open: the user asked for more explanation. The code-only terms are approved; **forward step** and **back step** are approved in meaning, their names still open for a prefix "Undo" (329).
- 2027-01-01, the user, on decision 2: OK as built, after more explanation. ADR 0020 says so now; no code changes.
- 2027-01-01, the user, on the terms: **Forward Undo Step** and **Back Undo Step** instead of "forward step" and "back step". In `GLOSSARY.md` (Internals), ADR 0020 and the comments in `core/src/history/`; the code name `is_forward_step` stays.
