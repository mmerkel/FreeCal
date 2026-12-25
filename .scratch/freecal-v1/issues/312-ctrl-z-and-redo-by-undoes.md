# 312: Ctrl+Z and redo by `undoes`

**What to build:** From the Undo and Divergence decisions (2026-12-23 and 2026-12-24, `.scratch/freecal-v1/undo-and-conflicts-decisions.md`), after 306. What is taken back is recorded on the Undo or redo, and Ctrl+Z and redo find their step by scanning the line (ADR 0020, "An Undo", "A redo", "What is taken back is recorded by `undoes`", "Ctrl+Z and redo scan the line", "Snapshots only in Read-only Calendars aren't in the list", "An Undo or redo that changes nothing is still made, empty").

- **The line:** every Snapshot that isn't an Incoming Sync Snapshot, newest ID first, by `snapshot.id`, not `made_at`. Undos are back steps, actions and redos forward steps.
- **Origin `redo`**, recorded, not recognised by its shape. Ctrl+Z takes back the newest forward step that no Snapshot names in `undoes`; redo the newest Undo that none names, if no action is newer. Ctrl+Z right after a redo is its exact inverse.
- **`undoes`** (ADR 0023): on an Undo or a redo, nullable, `UNIQUE`, a foreign key with `ON DELETE SET NULL`. The Store Check holds that the one named is older, an Undo names an action or a redo, a redo an Undo, and only those two name one. `CHECK ((origin = 'undo') = (undoes IS NOT NULL))` and its trigger (`core/src/store/schema.rs:208`, :213) follow.
- **Not candidates:** Snapshots only in Read-only Calendars (Undos likewise for redo), by the Events' current Calendar; back in their place once the mark is removed.
- **Empty Undos and redos are written:** an Undo or redo that changes nothing still writes its Snapshot, so its target is marked; the answer says "already as before". The Snapshot Writer's "no Snapshot for no change" and the Store Check get the exception for `undo` and `redo`; the drop (185) removes an empty one once its `undoes` is `NULL`.
- **Go:** `passes_over` (`core/src/history/undo.rs:683`) and the loop in `first_to_take_back`, the walk's jump, "in effect" on the Ctrl+Z path (`taken_back`, `in_effect`, `in_effect_somewhere`, `Store::undo_uids`, `core/src/store/sql/mod.rs:681`), and `snapshot.undo_over_later_change` (no code reads it).
- **Comments** in `undo.rs`, `lib.rs` (`Core::undo`, `Core::redo`) and `schema.rs` citing "in effect", "Redo" or "Limited to one Event" point to ADR 0020's new sections.

Spec: US-146; "Calendar History". ADRs 0020, 0023. Layout: "Tables (end state)".

**Blocked by:** 306

**Status:** ready-for-agent

**Effort:** M

- [ ] Ctrl+Z and redo by the scan: undo, redo, undo again, an action ending redo, Ctrl+Z after a redo its inverse (tests through the core interface)
- [ ] Order by Snapshot ID: a clock set back doesn't reorder the line
- [ ] Origin `redo`; `undoes` `UNIQUE` with `ON DELETE SET NULL`; the Store Check's rules, each with a test that breaks it
- [ ] A Snapshot only in a Read-only Calendar isn't reached, and is again once the mark is removed
- [ ] An Undo or redo that changes nothing writes an empty Snapshot, and Ctrl+Z moves on past its target; the drop removes it once its `undoes` is `NULL`
- [ ] `passes_over`, the "in effect" functions, `Store::undo_uids` and `undo_over_later_change` gone; comments point to ADR 0020's new sections

## Comments
