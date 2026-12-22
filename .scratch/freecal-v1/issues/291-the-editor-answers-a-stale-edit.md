# 291: The editor answers a Stale Edit

**What to build:** From the review of ticket 271 (with the user, 2026-12-19); rewritten from its grilling (2026-12-21), which moved the core's part into 292 to 296, and again from the grilling of 298 (2026-12-22), which made a Stale Edit combined or asked about in the editor instead of refused (ADR 0019, "A Stale Edit is no Conflict"). This ticket is the editor's part; the grid's (a drag, a delete, a count) is 301, the core's 302. Built once, in this form: nothing of the refusal-only reaction planned before.

- **Combined (Q30):** when Save comes back combined with a change made meanwhile (302), the editor closes as after any Save, and a toast names the Field Groups the other change touched: "Combined with a change made meanwhile: the location" (`src/lib/Toast.svelte`).
- **The Editor Notice** (new component, glossary): when Save comes back refused with the clashing Field Groups, the editor stays open with its draft, editable, and the Notice across its top: "“Standup” changed while you were editing: the time and the location", with "Save mine anyway" and "Take the current version". "Compare" is added by 205, which builds the view of two sides it opens (Q28).
- **Save mine anyway (Q26 a, Q36):** the same Save, with the reference the editor was opened with, asking the core to win by the Field Groups (302). It can itself come back combined or refused again, if another change came meanwhile; the Notice is then shown again.
- **Take the current version:** the draft is dropped without "Discard changes?" (the user chose it), and the details show the current state.
- **Deleted meanwhile (Q29):** "“Standup” was deleted meanwhile", with "Save mine anyway", which creates it again from the draft (302), and "Discard my changes". The Notice says plainly that it was deleted.
- **The early warning:** when the window reads again while the editor is open (`#onSignal`, `src/lib/windowModel.svelte.ts`) and the opened Occurrence's reference differs from the editor's, the Notice says at once "“Standup” changed while you were editing", with no choices yet: Save then combines or asks. Only the whole references are compared (`sameReference`, beside `sameIdentity`), so the version stays opaque.
- **One component for later Notices:** 205 shows the Notice of an Event in an open Conflict with the same component, so it takes a text and a list of choices, not this case's.
- All text in `src/i18n/en.ts`; Event titles are untrusted text.

Spec: US-156; "Creating and editing Events" and "Sync". ADRs 0019 ("A Stale Edit is no Conflict"), 0021. Layout: "By phase", 291.

**Blocked by:** 302, 303

**Status:** ready-for-agent

**Effort:** M

- [ ] A Save combined with a change made meanwhile closes the editor and shows the toast naming the other change's Field Groups (a window test)
- [ ] A Save refused with clashing Field Groups keeps the editor open with its draft and the Editor Notice; "Save mine anyway" saves winning by the Field Groups, "Take the current version" drops the draft (window tests)
- [ ] An Event deleted meanwhile gives the Notice with "Save mine anyway", which creates it again, and "Discard my changes" (a window test)
- [ ] The editor shows the Notice as soon as a new read gives the opened Occurrence another reference (a window test)
- [ ] The Notice is one component taking a text and choices, ready for 205's Conflict Notice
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

**2026-12-22, from the grilling of 298 (with the user):** idea 3 above was taken up and decided otherwise: a Stale Edit is never a Conflict. The body is rewritten: the core combines it by the Field Groups (302, on 300's comparison), and on a clash the editor asks at once in an Editor Notice (new glossary term, approved). The grid's part (a drag on a stale read opens the editor with the drag in its draft, Q27; a refused delete or count) moved to 301, to keep each ticket within one context window. Built once in this form; the refusal-only reaction planned on 2026-12-21 isn't built first.

**2026-12-22, from the grilling after 302:** `changedSinceRead` gains a third `meanwhile`, `unknown`: the core can't tell what changed (the read is older than 90 days, or names a Snapshot that doesn't exist). Word it plainly, e.g. "“Standup” may have changed meanwhile; look at it again", with no "Save mine anyway". Tickets 303 to 306 change how a read is named; the window still hands back the reference it got.
