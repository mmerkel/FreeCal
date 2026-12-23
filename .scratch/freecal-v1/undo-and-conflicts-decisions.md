# Undo and generalized conflicts: decisions in progress

From the discussion with the user starting 2026-12-23 (session "last"). Kept up to date as we go; written into ADRs, the glossary and tickets at the end, not before.

"Generalized conflict" here means one of the three cases that choose or combine between versions of one Event: (i) an Incoming Sync (Conflict, Server Event Merge, Server Event Replacement, untrusted base), (ii) an Undo or redo over later changes, (iii) a Stale Edit.

## Decided

1. **No Recurring Event is opened whole** (2026-12-23). The Asks First dialog's "Open" goes. It was the only place that opened a Recurring Event by its ID alone (`opensWhole`), and so the only reason for a change to a whole Recurring Event through `edit_event`/`reschedule_event`. These take a single Event or an Exception alone only, ideally by the type of their argument. Ticket 305 goes; 302's exception for a Recurring Event in `created_again`, `asksScope`'s second clause and `opensWhole` go; 304 shrinks. Editing the series stays possible through "All events" from any Occurrence.
   - Strongest con, accepted: one click more to edit a series, and "All events" (262: the series takes every value of the chosen Occurrence) isn't quite the same as editing the series directly.
2. **The Undo asks one question, not a list of Events left out** (2026-12-23, alternative A). An Undo or redo combines by Field Group where it can and is made at once. Where a later change clashes, it asks once, listing what clashes, with three answers:
   - **Cancel**.
   - **Undo and keep changes since**: per Event that clashes, each Field Group changed since stays as it is now, each one only the taken-back Snapshot changed goes back (`OnConflict::Win(Side::Ours)`); an Event deleted since stays deleted, one the Snapshot created and changed since stays; a Recurring Event whose shape clashes stays as it is now, whole.
   - **Undo and overwrite changes since**: what the Snapshot changed goes back even where changed since; Field Groups only the later change touched stay (`OnConflict::Win(Side::Theirs)`, ticket 300's rule); an Event deleted since comes back as before the Snapshot; one the Snapshot created is deleted, later edits included.
   - A redo says "Redo and keep …" / "Redo and overwrite …".
   - Either answer decides every Event, so nothing is left out and the Undo takes the Snapshot back whole: the next Ctrl+Z moves on (no Ctrl+Z stuck at a Snapshot held by a Conflict).
   - **Goes:** "Undo the others", "Undo all over the later changes", `UndoAnswer::TheOthers`, the left-out list's per-line actions ("Open", "Restore my version"; restoring stays in the Conflict list and the Event's History, 191, 205), and the one-sided Undo of a move (see 3).
   - Strongest cons, accepted: no undoing only the Events that don't clash; "keep" can give the combination the clash rule warns about (the time back, a later title kept), by the user's choice; the clashing changes a "keep" leaves in place can't be reached by Ctrl+Z any more, only by an Undo limited to one Event from the Calendar History.
3. **What can't be written is left out and named** (2026-12-23): an Event in a Read-only Calendar or a removed one, and a move whose other side can't be written. No one-sided restore or delete of a move. Ctrl+Z still passes over a Snapshot of which nothing can be written.
   - Strongest con, accepted: undoing a move into a Calendar since marked read-only does nothing for that Event; the toast says so.
4. **The question's text names what is lost** (2026-12-23), per Event: the clashing Field Groups and who made the later change, or that it was deleted since / comes back, e.g.

   > **Undo "Moved Standup" (10:14)?**
   > Some of it was changed again since:
   > - Standup: the time, changed on the server
   > - Gym: deleted since
   >
   > [Cancel] [Undo and keep changes since] [Undo and overwrite changes since]

   A Recurring Event taken back whole says so ("the series and one of its events were changed since"). The core adds the groups per Event (from `clashing_groups`) and whether it comes back or goes; the words for the Field Groups are shared with 291's Editor Notice. Estimated S, 150 to 300 lines.
5. **Wording: "overwrite"** (2026-12-23). "Undo and overwrite changes since" replaces "Undo all over the later changes" in the window, ADRs and glossary.
6. **`snapshot.undo_over_later_change` goes** (2026-12-23): no code reads it, ADR 0020 no longer asks for it, a yes/no can't record "keep" vs "overwrite", and the Calendar History can compute it from the Version Spans while the Snapshots are kept.
   - Strongest con, accepted: after the 90-day drop it can't be computed; by then it matters to no one.

7. **Ctrl+Z and redo order Snapshots by their ID** (2026-12-23), the line's order, not `made_at`, which a clock set back can reorder.
8. **A redo is a Snapshot origin of its own** (2026-12-23), recorded, not recognised by its shape (an Undo of an Undo).

9. **Model R: Ctrl+Z takes back the newest step, a redo included** (2026-12-23). L is every Snapshot that isn't an Incoming Sync Snapshot, newest ID first; Undos are back steps, actions and redos forward steps. Ctrl+Z takes back the newest forward step not taken back; redo takes back the newest Undo not taken back, if no action is newer (the user's next action ends redo). How "taken back" is recorded: decision 14. Ctrl+Z right after a redo is its exact inverse and never asks; today's rule (undo the original again) compared from scratch and could ask again.
   - Strongest con, accepted: ADR 0020 changes: Ctrl+Z after a redo no longer undoes the original action again.
10. **Only Ctrl+Z makes Undos; the History windows make user actions** (2026-12-23, option c). Both are actions like an edit, so Ctrl+Z takes them back.
    - **Restore Version** (glossary term, approved 2026-12-23), in the Event's History: the Event's whole state as it was at that point comes back: every Event Entry (series and Exceptions) in its current Calendar. No comparison and no question, because the result existed once and so always fits together. Exceptions created since end, an Event deleted since comes back, an Event moved since is restored in its current Calendar (the content holds no Calendar, ADR 0023). Not offered in a Read-only Calendar. The same operation serves a Conflict's "restore mine" (191), "Restore my version" after a Server Event Replacement (205) and the merge toast's "Undo" (ADR 0019).
    - **A Recurring Event warns before Restore Version**: the confirmation says the whole series and its events go back as they were, and names what is lost (Exceptions created or changed since). Wording open.
    - **Revert Change** (glossary term, approved 2026-12-23), in the Calendar History: takes back what one Snapshot changed and keeps what came after: the Undo's computation and the Undo Changed-Since Prompt (keep / overwrite), written as a user action with no `undoes` pointer. **An Incoming Sync Snapshot can be reverted too** (changed 2026-12-23 from "can't", for the bad sync: another client deletes 200 Events): the revert is the user's change and is sent. It always asks, even with nothing changed since, in the Undo Prompt with one more line: "This changes N Events on the server, for everyone who shares 'Team'." With nothing changed since, no list and one "Revert" button; never two dialogs in a row. Strongest con, accepted: one click more and one variant of the dialog; a threshold (say 10 Events) was declined as an arbitrary second rule.
    - **Goes:** the History Undo of a whole Snapshot and the Undo limited to one Event (`uid` of `Core::undo_snapshot`), and "in effect per Event" on the Ctrl+Z path (`taken_back`, `in_effect`, `in_effect_somewhere`, `Store::undo_uids`). The History lists Undos, redos, Restores and Reverts as lines of their own.
    - Strongest cons, accepted: Restore Version overwrites later changes to that Event without asking, the server's included, and sends them (the toast names it, Ctrl+Z takes it back); two words in the windows for similar ideas; the Undo Changed-Since Prompt can come up from inside the Calendar History.
11. **An Undo or redo that changes nothing still writes its Snapshot, empty** (2026-12-23, the user's proposal), so the Snapshot it takes back is marked (decision 14) and Ctrl+Z doesn't ask about it again; the toast says why ("already as before"). Passing over (`passes_over`, the loop in `first_to_take_back`) goes. The Snapshot Writer's "no Snapshot for no change", the Store Check and the drop's "Snapshots left empty go" get an exception for `undo` and `redo`: an empty one goes once no Snapshot names it in `undone_by`.
    - Snapshots only in Read-only Calendars aren't candidates (decision 14), so no empty Undo comes from a read-only mark. Strongest con, accepted: an exception to "no Snapshot for no change".
    - Empty Undos also come from the Undo Changed-Since Prompt: "keep changes since" when every Field Group the Snapshot changed was changed again since. The press counts as a step; the toast says nothing was undone because all of it was changed again. Cancel writes nothing and isn't a step.

12. **No Restore Version in the Calendar History** (2026-12-23). The user's idea was to restore a whole Snapshot: every Calendar as it was at that point. Declined as overkill (it overlaps the Backup restore). Each Event named in a Calendar History line opens that Event's History, where Restore Version is.
    - Strongest con, accepted: restoring many Events to one point takes one click per Event; Revert Change with "overwrite" covers most of it.
13. **The dialog is the Undo Changed-Since Prompt**, short **Undo Prompt** (2026-12-23; glossary term, Internals, next to Scope Prompt), replacing "Asks First dialog". The name says what it is about, not only when it appears; it also serves Revert Change, an Undo written as an action. Its text: "Some of it was changed again since:", then the list of decision 4.
    - Strongest con, accepted: a long name.
14. **`snapshot.undone_by` replaces `snapshot.undoes`** (2026-12-23, the user's proposal): a nullable, `UNIQUE` foreign key on the Snapshot taken back, naming the newer Undo or redo that took it back. Set once, in the transaction that writes that Undo; never cleared (taking back an Undo is recorded on the Undo).
    - Ctrl+Z: the newest forward step (action or redo) with `undone_by` `NULL`; redo: the newest Undo with `undone_by` `NULL` and no action newer. A scan, no jumps, so leaving Snapshots out of the list can't make Ctrl+Z skip anything.
    - **Snapshots only in Read-only Calendars aren't candidates** (Undos likewise for redo); the Events' current Calendar counts. Once the mark is removed they come back in their place. A Snapshot partly in one is a candidate, its read-only part left out and named (decision 3).
    - `UNIQUE` makes the Local Store hold "a Snapshot is taken back at most once". The Store Check holds the rest: the one named is newer, an Undo takes back an action or a redo, a redo an Undo. The toast and the History find what an Undo took back through the unique index.
    - **Revert Change doesn't set `undone_by`** (it is an action): Ctrl+Z reaching a Snapshot already reverted finds it as before and writes an empty Undo. Marking it would make "taken back" depend on whether the reverting one was taken back, a recursion.
    - `ON DELETE SET NULL`. A Calendar's removal deletes a Snapshot and its Undo both or neither; the drop deletes the older first. If a Snapshot partly left out outlives its Undo, Ctrl+Z may reach it again and can't undo it (the version before it is dropped): the Undo ends with a message, no rule of its own.
    - Replaces: the jump of the walk, a `calendar.read_only_from` column (declined, alternative D), `snapshot.undoes` as a nullable foreign key (briefly decided earlier).
    - Strongest cons, accepted: a Snapshot row is no longer written only once (an Undo writes into the one it takes back); redo needs the ID comparison with the newest action.
15. **New Snapshot kinds** (2026-12-23; code only, approved): origin `redo`; `user_action` `restored_version` (Restore Version) and `reverted_change` (Revert Change), both with origin `user`.
16. **Accepted losses against the plan before** (2026-12-23): no undoing only the Events that don't clash (decision 2); changes made before a read-only mark come back into Ctrl+Z once it is removed (decision 14). The rework of 180, 181 and 183 and the rewrite of ADR 0020 are the price; now, with no real Local Store, is the cheapest time.

## Open

- **Code names, if agreed** (new terms, code only): one enum `WhenClashing { Refuse, Anyway }` for the Stale Edit (`StaleChoice`) and, extended by "keep", the Undo's answer (`UndoAnswer`). To settle with decision 2's three answers.
- **Merging in the Undo Prompt** ("keep changes since" combines by Field Group): settle together with (1) and (2), so the Undo Prompt, the Incoming Sync and the Stale Edit combine by one rule.
- **(1) Parallels.** Undo and Incoming Sync merge three stored states of one Event (no intent); a Stale Edit has the user's intent. Proposal: one place that decides an Event's state afterwards (now in `history/undo.rs`: `compared`, `in_one_form`, `as_before`), used by Undo and the Incoming Sync Plan (189); a Stale Edit applies the user's change to the current state after a Field Group clash check, rather than merging states (would shrink 306). One compare view in the window for the three cases.
- **(2) Recurring Events.** Proposal: compare by Event Entry, not by Occurrence (needs 282 for the sync); a combination that isn't a valid state of the Event is a Conflict (replaces `as_before`, makes 217 unnecessary); winning by Field Group within one Event Entry (Entry Conflict, new term) and the winner's whole state for a Shape Conflict (new term). Radical alternative: a Recurring Event with Exceptions is one unit.
- **Imports as a fourth case** (the user, 2026-12-23): consider an import over Events that exist as a generalized conflict too, when discussing (1) and (2). Today an import replaces everything with its UID (255).
- ~~**Undo order**~~: settled in decisions 7 to 11.
