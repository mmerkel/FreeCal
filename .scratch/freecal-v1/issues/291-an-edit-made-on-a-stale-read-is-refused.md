# 291: An edit made on a stale read is refused

**What to build:** From the review of ticket 271 (with the user, 2026-12-19); rewritten from its grilling (2026-12-21), which moved the core's part into 292 to 296. This ticket is the window's part: when the core refuses a change with `ChangedSinceRead` (294 to 296), the user is told, the window reads again, and the user decides on what is there now. A Conflict with a dialog opened by itself takes its place later (298).

- **The case that found it:** a single Event the grid shows gets a repeat rule from a sync; the user drags it before the grid reads again. Today the window asks no Scope Prompt and moves the whole Recurring Event. From 294 the core refuses the move; here the grid puts the Occurrence back, says why, reads again, and the next drag asks the Scope Prompt.
- **The editor (Q11 a):** on a refused Save the editor stays open with the draft and the message, and Save stays refused, as the draft keeps the reference it was opened with. Cancel goes back to the details, which show the current state.
- **The early warning:** when the window reads again while the editor is open (`#onSignal`, `src/lib/windowModel.svelte.ts`) and the opened Occurrence's reference differs from the editor's, the editor shows the same message at once, before Save. Only the whole references are compared (`sameReference`, beside `sameIdentity`), so the version stays opaque.
- **The deletes and the Scope Prompt:** a refused delete or count says the same and reads again; the Scope Prompt closes.
- **The text:** "This event changed in the meantime. Look at it again and repeat your change." (`src/i18n/en.ts`), expected to change with 298.

Spec: "Creating and editing Events" and "Sync" (no new behaviour beyond the refusal). ADR 0021. Layout: "By phase", 291.

**Blocked by:** 296

**Status:** ready-for-agent

**Effort:** M

- [ ] A drag refused with `ChangedSinceRead` puts the Occurrence back, says why and reads again; a drag of an Event that got a repeat rule since the grid's read then asks the Scope Prompt (a window test)
- [ ] A refused Save keeps the editor open with its draft and the message; Save stays refused; Cancel shows the current details (a window test)
- [ ] The editor warns as soon as a new read gives the opened Occurrence another reference (a window test)
- [ ] A refused delete or count says why and reads again (a window test)
- [x] The questions above decided and recorded here

## Comments

**2026-12-19, ideas from the user, not yet discussed:** recorded to take up when the ticket is grilled; nothing here is decided, and the body above stands until then.

1. **Name Events by their Entry Version instead of their Event Entry.** The grid, and perhaps the window more widely, could name an Event by the Entry Version ID it read in place of the Event Entry ID, and an Occurrence by its Entry Version ID (with the recurrence ID for an Occurrence no Exception changed) in place of today's Occurrence Name. The Event Entry ID can still be reached through the Entry Version when it is needed, and every name the window hands back would then show whether what it read has gone stale. To discuss: go through the elements of the window one by one (the grid, the editor, the sidebar, the Conflict list and the others) and decide which ID each would better use, and whether this can be done cleanly on everything the window touches.
2. **What can make a read stale.** Whether an Entry Version the window read can stop being current only through an Incoming Sync, or also in other ways. To discuss.
3. **A stale read starts a Conflict.** At least if (2) finds that only an Incoming Sync makes a read stale: instead of only refusing the edit, start a Conflict, perhaps going right away to the dialog that shows the server's version beside the user's, with an explanatory text of its own for this case. Options to discuss:
   - (a) The edit the user tried (the drag, or the editor's draft) is stored as the User's Version of a new Conflict, kept like that of any other Conflict, Conflict Expiry included.
   - (b) The dialog only shows what the user tried beside what is there now, and nothing is stored until the user picks.

**2026-12-21, decisions of the grilling (with the user):** the body above is rewritten from them; 292 to 296 hold the core's part, 297 and 298 the questions put aside.

- **Q1, what an edit checks:** an Occurrence Reference, an Occurrence Identity with the Occurrence Version it was read at and its Event Kind. The version is the Entry Version of the Event Entry without a recurrence ID in the Calendar and UID, and that of the Exception at the Occurrence's recurrence ID, each or none (a hash of every Exception would have to cover them all; the pair is exact). Plain on the wire, opaque in TypeScript; its Rust fields only in the Local Store and History. Every edit, delete and count takes it, checked in the write's Database Transaction.
- **Q1 (6), the Exceptions a wider scope writes:** the counts give an Event Fingerprint, a hash of all the Event's current Entry Version IDs (a list could be long); only the choices "this and following" and "all events" hand it back, by type (narrowed in the critique after the grilling).
- **The Occurrence Identity** replaces the Occurrence Name: `{ event, recurrenceId? }`, the window may read `event`; a recurrence ID only for an Occurrence no Exception changed, as an Exception's can change its form. `Occurrence.event` and `Event.id` go (idea 1: identity and version stay apart, bundled in the reference).
- **The Event Kind** is in the reference, computed by the core and ignored on input. A "repeats" flag with the window working the kind out from the version's slots was agreed first and dropped in the critique: it copied the core's rule and opened the version.
- **Q2:** a change to Unimplemented Fields only refuses too; no second rule. Spurious refusals (a server rewriting a change after it is sent, chiefly after working offline, or the same content with a new ETag) are left to a merge by Field Group like the Undo's, considered with 298.
- **Idea 2, what makes a read stale:** chiefly an Incoming Sync; an Undo or an import between the grid's read and a drag can too, as they are blocked only while a dialog is open. The check doesn't care which.
- **Q4 (a):** refusal now and the window reads again; a Conflict with a dialog opened by itself later, discussed apart (298). What carries over: the reference, the version, the fingerprint, the check and the error; the window's reaction and the text get replaced.
- **Q6:** Event Fingerprint, glossary (Internals).
- **Q7:** `CoreError::ChangedSinceRead` (code only), with the text in the body, for now.
- **Q8:** Exceptions that name no Occurrence or have no Recurring Event: ticket 297.
- **Q9 (a):** `Event` becomes `OccurrenceDetails` (code only), read by `Core::occurrence_details(identity)`; the write names stay, `edit_event`'s is a later follow-up.
- **Q10 (b):** the selection is the identity, the "whole" flag goes; an Exception asks the Scope Prompt wherever it was opened.
- **Q11 (a):** the editor stays open with the draft and the message, Save stays refused, Cancel shows the details. Plus the early warning (critique).
- **Deleting a whole Recurring Event** also deletes Exceptions that arrived after the read: accepted (295).
- **New terms approved:** Occurrence Identity (replaces Occurrence Name), Occurrence Version, Occurrence Reference, Event Fingerprint (glossary, Internals); `OccurrenceDetails`, `ChangedSinceRead` (code only).
- **Split:** 292 identity, 293 details by identity, 294 reference and edits, 295 deletes and counts, 296 fingerprint, 291 the window; things may break between them where it saves work, with tests switched off naming the ticket that switches them on.
