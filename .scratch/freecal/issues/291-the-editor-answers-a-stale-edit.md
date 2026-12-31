# 291: The editor answers a Stale Edit

**What to build:** From the review of ticket 271 (with the user, 2026-12-19); rewritten from its grilling (2026-12-21), from the grilling of 298 (2026-12-22), and again on 2026-12-25 for the Undo and Divergence decisions (`.scratch/freecal/later/undo-and-conflicts-decisions.md`): a Stale Edit is merged, or asked about in the Field Group Comparison, never refused (ADR 0019, "A Stale Edit is no Conflict"; ADR 0024, "A Save over a changed Event is a Stale Edit"). This ticket is the editor's part; the grid's (a drag, a delete) is 301, the core's 311 and 306. Built once, in this form.

- **Merged:** when Save comes back merged with a change made meanwhile (311), the editor closes as after any Save, and a toast names the Field Groups the other change touched: "Combined with a change made meanwhile: the location" (`src/lib/Toast.svelte`).
- **On a Clash** Save comes back with the Divergences and writes nothing: the Field Group Comparison (316) opens over the editor, labelled "Changed meanwhile" / "Your edit", every row preset and the clashing ones marked; the Event Comparison List (320) where the edit spans several UIDs (a move, "this and following"). Save there writes through 311's second call and closes the editor; it can itself come back merged or with Divergences again, if another change came meanwhile. **Cancel goes back to the editor with the draft kept**, editable, and the Editor Notice says it changed meanwhile.
- **Deleted meanwhile:** no question of its own: a change against a deletion is a whole-Event Clash row in the Field Group Comparison ("deleted since"); choosing "Your edit" brings it back with its UID (ADR 0024, "A change chosen over a deletion keeps its UID").
- **The Editor Notice** (glossary) stays a notice: a strip across the editor's top with a text and a list of choices, one component (`src/lib/EditorNotice.svelte`, new), so 205 shows an Event in Conflict with it. Here it says "“Standup” changed while you were editing" (or "was deleted while you were editing"), with no choices: Save then merges or asks.
- **The early warning:** when the window reads again while the editor is open (`#onSignal`, `src/lib/windowModel.svelte.ts`) and the opened Occurrence's reference differs from the editor's, the Notice shows at once. Only the whole references are compared (`sameReference`, beside `sameIdentity`), so the reference stays opaque.
- **A read the core refuses** (a Snapshot newer than the newest, which only a bug gives; 311): "“Standup” may have changed meanwhile; look at it again", the draft kept, Save refused until the details are read again.
- **The words for the Field Groups** are one table in `src/i18n/en.ts`, shared with 316's rows and its "what is lost".
- All text in `src/i18n/en.ts`; Event titles are untrusted text.

Spec: US-156, US-157; "Creating and editing Events" and "Sync". ADRs 0019 ("A Stale Edit is no Conflict"), 0024 ("One dialog for every Divergence"), 0021. Layout: "By phase", 291.

**Blocked by:** 306, 320

**Status:** ready-for-agent

**Effort:** M

**Version:** 0.3

- [ ] A Save merged with a change made meanwhile closes the editor and shows the toast naming the other change's Field Groups (a window test)
- [ ] A Save on a Clash opens the Field Group Comparison labelled "Changed meanwhile" / "Your edit"; its Save writes and closes the editor; its Cancel goes back to the editor with the draft and the Notice (window tests on the fake core)
- [ ] An edit over several UIDs (a move) on a Clash opens the Event Comparison List
- [ ] An Event deleted meanwhile is a whole-Event row; "Your edit" brings it back (a window test)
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

**2026-12-25, rewritten for the Undo and Divergence decisions** (batch D7 of `.scratch/freecal/later/undo-and-conflicts-decisions.md`): the Editor Notice's choices ("Save mine anyway", "Take the current version", "Discard my changes") give way to the Field Group Comparison (316), opened by Save on a Clash, its Cancel back to the editor with the draft; "Take the current version" is its "All changed meanwhile". Deleted meanwhile is a whole-Event row, and the Event comes back with its UID. `meanwhile: unknown` stays only for a Snapshot newer than the newest (311); a read no longer kept is a Two-Way Comparison. Blocked by 306 (scoped edits) and 320 (the dialogs) in place of 302 and 303. Inferred in D7, for review: the Editor Notice is a new component, `src/lib/EditorNotice.svelte`; after a refused read, Save stays refused until the details are read again.

2026-12-25: the user approved the component's name `EditorNotice.svelte` (`src/lib/`), code only.

2026-12-26 (review of 321): Event Kind is now Occurrence Kind (`OccurrenceKind`, `OfTheRule` for an Occurrence of the rule), and the core no longer ignores it on input: the one check of a reference (`Opened::find_as_read`, `core/src/event/mod.rs`) judges the kind at the reference's Snapshot, and a kind the read didn't give, or one the call doesn't take, is a bug that stops FreeCal (ticket 321). `the_event_kind_handed_back_is_ignored` is now `a_kind_other_than_the_read_gave_is_a_bug` (`core/tests/stale_reads.rs`).

- 2026-12-31 (session 3 of the 0.1 plan): Not in 0.1 (`release-0.1.md`): every Stale Edit is refused (330), and the code that combined one is deleted (tag `design/before-0.1`). This ticket's "today" is that code; check its premises against 330 before starting. Whether it is built is decided after some weeks of daily use (ADR 0027).
