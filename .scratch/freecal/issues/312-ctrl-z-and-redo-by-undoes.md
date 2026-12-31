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

**Status:** ready-for-agent

**Effort:** M

**Version:** 0.1

- [ ] Ctrl+Z and redo by the scan: undo, redo, undo again, an action ending redo, Ctrl+Z after a redo its inverse (tests through the core interface)
- [ ] Order by Snapshot ID: a clock set back doesn't reorder the line
- [ ] Origin `redo`; `undoes` `UNIQUE` with `ON DELETE SET NULL`; the Store Check's rules, each with a test that breaks it
- [ ] A Snapshot only in a Read-only Calendar isn't reached, and is again once the mark is removed
- [ ] A blocked step stays the next one for Ctrl+Z and for redo; removing a Calendar, the one thing that deletes Snapshots in 0.1, leaves a line the Store Check passes and Ctrl+Z works on
- [ ] `passes_over`, the "in effect" functions, `Store::undo_uids` and `undo_over_later_change` gone; comments point to ADR 0020's new sections

## Comments

- 2026-12-31 (session 3 of the 0.1 plan): reduced, and blocked by 329 in place of 306. The empty Undo moved to 313. Strongest con of keeping `ON DELETE SET NULL`, which 0.1 needs only when a Calendar is removed: a rule in the schema for a drop that comes in 0.3; without it 185 would need a migration.
- 2026-12-31 (329): the order by Snapshot ID is done already, for Ctrl+Z and redo (329, decision 1), with tests for a clock set back; `first_to_take_back` and `passes_over` are gone. Left here: "in effect" and the walk, `Store::undo_uids`, `undo_over_later_change` (always 0 since 329), and the origin `redo`.
