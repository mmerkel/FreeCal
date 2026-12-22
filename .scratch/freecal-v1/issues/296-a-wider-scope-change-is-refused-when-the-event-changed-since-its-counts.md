# 296: A wider-scope change is refused when the Event changed since its counts

**What to build:** From the grilling of ticket 291 (with the user, 2026-12-21, Q1 6 and Q6, and the critique after it). A change to "this and following" or "all events" writes Exceptions the window never read. The Scope Prompt's counts give an Event Fingerprint, the change hands it back, and the core refuses the change when any of the Event's Event Entries changed since the counts.

- **The Event Fingerprint:** a hash of the current Entry Version IDs of all of the Event's Event Entries in its Calendar and UID, the Recurring Event's and every Exception's (`CurrentVersions`, `core/src/store/mod.rs`), computed in the counts' read. `ExceptionCounts` carries it, opaque in TypeScript.
- **Only for the wider scopes:** `ScopeChoice` (`core/src/event/scope.rs`) carries the fingerprint in its choices for "this and following" and "all events", by its type, and not for "this": the Occurrence Reference covers what "this" writes, and a fingerprint there would refuse it over another Exception's change. Where the counts are none (an Exception that names no Occurrence of its rule, `#askScope`, `src/lib/windowDialogs.svelte.ts`), the choice is "this" and needs none.
- **The check:** in the write's Database Transaction, after the reference's; a changed fingerprint is `ChangedSinceRead`, as 294.
- **The window:** the Scope Prompt hands the counts' fingerprint back with the user's choice (`ScopeDialog.svelte`, `windowDialogs.svelte.ts`).

Spec: "Creating and editing Events" (the scope question). ADR 0021, ADR 0022. Layout: "By phase", 296.

**Blocked by:** 295

**Status:** ready-for-agent

**Effort:** M

- [ ] `ExceptionCounts` carries an Event Fingerprint; the choices for the wider scopes take it by type, "this" doesn't
- [ ] A wider-scope edit and move is refused with `ChangedSinceRead` when an Exception the window never read changed since the counts, writing nothing; a "this" change goes ahead (a core test each)
- [ ] The Scope Prompt hands the fingerprint back (a window test)
- [ ] `GLOSSARY.md` follows: Event Fingerprint as written for this ticket, checked against what was built

## Comments

From the review of ticket 294 (with the user, 2026-12-22, decision 8): an Event opened whole (an Occurrence Identity without a recurrence ID) is edited and moved as a whole (`edit_event`, `reschedule_event`, `core/src/event/scope.rs`) without a Scope Prompt, so without counts, yet a Recurring Event's edit writes over its Exceptions and removes those whose Occurrence it drops. Its Occurrence Reference covers only the Recurring Event's own Entry Version. This ticket extends the Event Fingerprint to it: the details of an Event opened whole carry the fingerprint, and the whole-Event edit and move hand it back and are refused with `ChangedSinceRead` when any of the Event's Event Entries changed since.

- [ ] An edit and a move of a Recurring Event opened whole are refused with `ChangedSinceRead` when an Exception changed since its details were read, writing nothing (a core test each)
