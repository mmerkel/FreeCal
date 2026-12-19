# 291: An edit made on a stale read is refused

**What to build:** From the review of ticket 271 (with the user, 2026-12-19). Every edit and delete the window sends names the Entry Version it read beside the Event Entry ID or Occurrence Name, and the core refuses it when that Entry Version is no longer current, so the window reads again and the user decides on what is there now. Today a change can land between the window's read and the user's edit, as a sync does, and the edit then goes ahead on what the user no longer sees.

- **The case that found it:** a single Event the grid shows gets a repeat rule from a sync; the user drags it before the grid reads again. The window decides by the Event Kind it read (single), asks no Scope Prompt and sends `reschedule_event`, which moves the whole Recurring Event, every Occurrence (checked in 271's review; one Undo takes it back). The other stale drops are safe and tested in `core/tests/recurrence_scopes.rs` (`a_drop_on_…`).
- **The interface:** the Entry Version ID (`EntryVersionId`, `core/src/store/mod.rs`, `pub(crate)` today) on `Event` and `Occurrence`, branded in TypeScript, and as an argument of `edit_event`, `reschedule_event`, `edit_occurrence`, `reschedule_occurrence`, `delete_event`, `delete_occurrence` and their counts (`exception_counts`, `reschedule_exception_counts`); a new error for a stale one, shown to the user (ADR 0021), after which the window reads again.
- **To decide (grilling):**
  - Which Entry Versions an edit checks: only the one of the Event Entry it names, or also those of the Exceptions an edit in "this and following" or "all events" writes, which the window never read. Con of only the named one: a scope edit still goes ahead over an Exception a sync changed since; con of all: the window must carry versions it never shows.
  - A sync that changes only Unimplemented Fields makes a new Entry Version too, so the edit is refused though nothing the user sees changed. Con of comparing the Managed Fields instead: a second rule beside the Entry Version.
  - What the window does on the refusal: read again and keep the editor's draft, or close it. Con of keeping it: a draft made on fields that changed under it.
  - An Undo brings back an earlier Entry Version (ADR 0020), so a read from before a change and its Undo is current again; that is right, as its fields are the same.

Spec: "Creating and editing Events" and "Sync" (no new behaviour beyond the refusal). ADR 0020, ADR 0021, ADR 0023. Layout: none yet.

**Blocked by:** 290

**Status:** needs-triage

**Effort:** L

- [ ] An edit or delete that names an Entry Version that is no longer current is refused with its own error, and the Local Store is unchanged (a core test per operation)
- [ ] The window shows the refusal and reads again; a drag of an Event that got a repeat rule since the grid's read asks again instead of moving the whole series (a window test)
- [ ] `Event` and `Occurrence` carry their Entry Version ID, branded in TypeScript (`src/test/ids.ts` makes it)
- [ ] The questions above decided and recorded here

## Comments

**2026-12-19, ideas from the user, not yet discussed:** recorded to take up when the ticket is grilled; nothing here is decided, and the body above stands until then.

1. **Name Events by their Entry Version instead of their Event Entry.** The grid, and perhaps the window more widely, could name an Event by the Entry Version ID it read in place of the Event Entry ID, and an Occurrence by its Entry Version ID (with the recurrence ID for an Occurrence no Exception changed) in place of today's Occurrence Name. The Event Entry ID can still be reached through the Entry Version when it is needed, and every name the window hands back would then show whether what it read has gone stale. To discuss: go through the elements of the window one by one (the grid, the editor, the sidebar, the Conflict list and the others) and decide which ID each would better use, and whether this can be done cleanly on everything the window touches.
2. **What can make a read stale.** Whether an Entry Version the window read can stop being current only through an Incoming Sync, or also in other ways. To discuss.
3. **A stale read starts a Conflict.** At least if (2) finds that only an Incoming Sync makes a read stale: instead of only refusing the edit, start a Conflict, perhaps going right away to the dialog that shows the server's version beside the user's, with an explanatory text of its own for this case. Options to discuss:
   - (a) The edit the user tried (the drag, or the editor's draft) is stored as the User's Version of a new Conflict, kept like that of any other Conflict, Conflict Expiry included.
   - (b) The dialog only shows what the user tried beside what is there now, and nothing is stored until the user picks.
