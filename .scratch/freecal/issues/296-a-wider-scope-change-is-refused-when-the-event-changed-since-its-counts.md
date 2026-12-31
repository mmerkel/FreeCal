# 296: A wider-scope change is refused when the Event changed since its counts

**What to build:** From the grilling of ticket 291 (with the user, 2026-12-21, Q1 6 and Q6, and the critique after it). A change to "this and following" or "all events" writes Exceptions the window never read. The Scope Prompt's counts give an Event Fingerprint, the change hands it back, and the core refuses the change when any of the Event's Event Entries changed since the counts.

- **The Event Fingerprint:** a hash of the current Entry Version IDs of all of the Event's Event Entries in its Calendar and UID, the Recurring Event's and every Exception's (`CurrentVersions`, `core/src/store/mod.rs`), computed in the counts' read. `ExceptionCounts` carries it, opaque in TypeScript.
- **Only for the wider scopes:** `ScopeChoice` (`core/src/event/scope.rs`) carries the fingerprint in its choices for "this and following" and "all events", by its type, and not for "this": the Occurrence Reference covers what "this" writes, and a fingerprint there would refuse it over another Exception's change. Where the counts are none (an Exception that names no Occurrence of its rule, `#askScope`, `src/lib/windowDialogs.svelte.ts`), the choice is "this" and needs none.
- **The check:** in the write's Database Transaction, after the reference's; a changed fingerprint is `ChangedSinceRead`, as 294.
- **The window:** the Scope Prompt hands the counts' fingerprint back with the user's choice (`ScopeDialog.svelte`, `windowDialogs.svelte.ts`).

Spec: "Creating and editing Events" (the scope question). ADR 0021, ADR 0022. Layout: "By phase", 296.

**Blocked by:** 295

**Status:** done

**Effort:** M

- [x] `ExceptionCounts` carries an Event Fingerprint; the choices for the wider scopes take it by type, "this" doesn't
- [x] A wider-scope edit and move is refused with `ChangedSinceRead` when an Exception the window never read changed since the counts, writing nothing; a "this" change goes ahead (a core test each)
- [x] The Scope Prompt hands the fingerprint back (a window test)
- [x] `GLOSSARY.md` follows: Event Fingerprint as written for this ticket, checked against what was built

## Comments

From the review of ticket 294 (with the user, 2026-12-22, decision 8): an Event opened whole (an Occurrence Identity without a recurrence ID) is edited and moved as a whole (`edit_event`, `reschedule_event`, `core/src/event/scope.rs`) without a Scope Prompt, so without counts, yet a Recurring Event's edit writes over its Exceptions and removes those whose Occurrence it drops. Its Occurrence Reference covers only the Recurring Event's own Entry Version. This ticket extends the Event Fingerprint to it: the details of an Event opened whole carry the fingerprint, and the whole-Event edit and move hand it back and are refused with `ChangedSinceRead` when any of the Event's Event Entries changed since.

- [x] An edit and a move of a Recurring Event opened whole are refused with `ChangedSinceRead` when an Exception changed since its details were read, writing nothing (a core test each)

Started from commit 8d84cd7.

Implemented (Claude, 2026-12-22, user away):

- **Decided with the user (2026-12-22):** only the details of an Event opened whole (an identity without a recurrence ID) carry the Event Fingerprint (`OccurrenceDetails::fingerprint`, an `Option`, `core/src/event/mod.rs`); an Occurrence's carry none, as its changes hand back the counts'. Strongest con: whether it is there depends on how the Event was opened, at run time, not on the type. First built as every Occurrence's details carrying one; changed after the user's question. Test: `only_the_details_of_an_event_opened_whole_carry_a_fingerprint` (`core/tests/stale_reads.rs`).
- **Kept with the user (2026-12-22):** the edit and the move of an Event opened whole (`Core::edit_event`, `Core::reschedule_event`) take an optional fingerprint; only a Recurring Event checks it, and refuses `ChangedSinceRead` without one. Strongest con: the need is by the Event's kind at run time, not by type, and without a fingerprint the refusal names a change that may not have happened. For: a grid drag of a single Event or an Exception has no details to take one from (the window hands none there), and a Recurring Event's grid drag goes through the Scope Prompt.
- **Approved by the user (2026-12-22), with WiderChoice and Chosen (code only):** `ScopeChoice` became an enum: "this" (`ScopeChoice::This`), or "this and following"/"all events" holding a **WiderChoice** (new term, code only) with the fingerprint and the two Exception flags; on the wire `{ scope: 'this' }` or `{ scope, fingerprint, exceptionsToo, removeDropped }`. The steps of a change take a **Chosen** (new term, code only, `core/src/event/scope.rs`), the checked choice without the fingerprint. Strongest con: two types for one choice, and `ScopeChoice` is no longer `Copy`. For: "this" carries no fingerprint and no Exception flags by its type, as the ticket asks.
- **Approved by the user (2026-12-22):** a wider choice's fingerprint is checked right after the reference (`ScopeChoice::checked`), before the core knows whether the Occurrence changes alone (an Exception that names no Occurrence of its rule). Strongest con: such a change, handed a wider choice, is refused over another Exception's change though it writes none. For: one place for the check; the window sends "this" there, as the counts are none.
- **Decided with the user (2026-12-22):** the fingerprint is a 64-bit SipHash (Rust's `DefaultHasher`) over the sorted pairs of Event Entry ID and Entry Version ID, as 16 hex characters, a string on the wire as a JSON number would lose precision in the window past 2^53 (`CurrentVersions::fingerprint`, `core/src/store/mod.rs`); TypeScript brands it as a string. Strongest con: Rust doesn't promise the same hash across its versions, so a fingerprint holds only within one run of the app and must never be stored. First built as SHA-256; changed as the smaller hash does as well here.
- Tests: `core/tests/stale_reads.rs` refuses a wider-scope edit and move, for "this and following" and "all events", when an Exception was made or changed since the counts, writing nothing; goes ahead with current counts (after an Undo back to them too) and for "this" after another Exception changed; refuses a Recurring Event opened whole's edit and move after an Exception changed since its details, or without a fingerprint; an Exception opened whole needs none. Window: `src/lib/ScopeDialog.test.ts` checks each choice hands back the counts' fingerprint for a wider scope and none for "this"; `windowDialogs.test.ts` checks Save hands back the details' fingerprint.
- Departures from the layout plan: noted on its line for 296 (the enum, `Chosen`, the details' fingerprint and the whole-Event parameter).
- Switched-off tests: none turned off or on.
- New terms: **WiderChoice** (code only), **Chosen** (code only); test helpers `removing_dropped` and `fingerprint` (`core/tests/support/mod.rs`).
- Conformance Breaches: none.

2026-12-22: Review of 8d84cd7..775c545.

- Fixed, test gap: the refusal of a Recurring Event opened whole was tested only for an Exception made since its details, not one changed since; `a_recurring_event_opened_whole_is_refused_when_an_exception_changed_since_its_details` (`core/tests/stale_reads.rs`) now covers both.
- Fixed, hard: the layout plan's "By phase" box for 296 was ticked by the implementation commit, not the review; it stays ticked, as this review's.
- Fixed, hard: the "(new term)" mark left on the approved **Chosen** (`core/src/event/scope.rs`).
- Fixed, hard (comments made untrue): `CoreError::ChangedSinceRead` (`core/src/error.rs`) now names a fingerprint no longer current or none; the core's `edit_event` and `edit_occurrence` (`core/src/event/scope.rs`) name their fingerprint refusals.
- Fixed, judgement (comments made untrue): "refused as `edit_occurrence` refuses" for the counts, which take no fingerprint (`exception_counts` in `scope.rs`, `Core::exception_counts` in `lib.rs`, `exceptionCounts` in `CoreApi.ts`); "none for an Occurrence" for the details' fingerprint, which an Exception's details carry wherever it was opened, as its identity has no recurrence ID (`OccurrenceDetails::fingerprint`, `core/src/event/mod.rs`; the editor's `fingerprint`, `windowDialogs.svelte.ts`; `GLOSSARY.md`, Event Fingerprint); the window's grid move said an Exception moves without the Scope Prompt, but only a single Event or an Exception that changes alone does (`windowDialogs.svelte.ts`; the comment "Kept with the user" above says the same of "a grid drag of an Exception", left as written); "the UID's Events" for the Event's Event Entries in its Calendar and UID (`Loaded::fingerprint`, `Loaded::check_fingerprint`); `EventFingerprint`'s "is never stored", which named nothing that enforces it, now says what holds (it compares equal within one run, and nothing stores one).
- Fixed, judgement: `GLOSSARY.md`, Event Fingerprint: "a change to one Occurrence alone, a single Event or an Exception opened whole doesn't hand one", but an Exception opened whole asks the Scope Prompt and its wider choice hands one; now "one Occurrence alone ("this", or an Exception changed whole) or a single Event". Occurrence Version: an Event opened whole isn't made stale by an Exception's change, "its Event Fingerprint covers those" added.
- Declined, test gap: no refusal test checks that no Unsent Change is written on a server Calendar. The check runs in the write's Database Transaction before any write, and no new Snapshot shows that it wrote nothing, as in 294's and 295's tests. Strongest con: an Unsent Change written outside the Snapshot would go unseen.
- Declined, smell (Repeated Switches): the three-arm match on `ScopeChoice` in `ScopeChoice::checked` and the test helpers `choice` and `removing_dropped` (`core/tests/support/mod.rs`). Two of them are test helpers that build or change a choice, and an accessor on `ScopeChoice` just for them would add core API that only tests use. Strongest con: a fourth scope would need three edits.
- Declined, smell: `check_fingerprint(Some(&wider.fingerprint))` wraps a value that is always there, so that one check serves both callers. Strongest con: one `Some` the type doesn't need.
- Declined, new terms: the helpers built from approved terms (`ScopeChoice::checked`, `Chosen::wider`, `Loaded::fingerprint`, `Loaded::check_fingerprint`, `CurrentVersions::fingerprint`, `EventFingerprint::sample`, `eventFingerprint` in `src/test/ids.ts`) need no approval, as their names are the glossary's Event Fingerprint and the approved Chosen.
- Observed, not a finding against 296: a whole delete of a Recurring Event (`Core::delete_event`) takes along Exceptions made since the read, without a fingerprint, as decided in 295.
- Decisions for review: none new.
- Follow-ups: none.
- New terms: `removing_dropped` (code only) and `fingerprint` (code only), test helpers in `core/tests/support/mod.rs`; **wider scope** (new term, glossary): "this and following" and "all events" together, as the core's docs, `CoreApi.ts`, a test name and this ticket's title use it.
- Conformance Breaches: none.
