# 315: No Recurring Event is opened whole

**What to build:** From the Undo and Divergence decisions (2026-12-23, `.scratch/freecal/later/undo-and-conflicts-decisions.md`), after 304 (which dropped the Event Fingerprint from `edit_event` and switched off the tests of a Recurring Event opened whole until this ticket). The Asks First dialog's "Open" was the only place that opened a Recurring Event by its ID alone (`opensWhole`), and so the only reason for a change to a whole Recurring Event through `edit_event` and `reschedule_event` (ADR 0020, "No Recurring Event is opened whole"). Takes over 305 (`wontfix` since 2026-12-25) and the whole-Recurring-Event part of 304. The series is still edited through "All events" from any Occurrence.

- **The core:** `edit_event` and `reschedule_event` take a single Event or an Exception alone, ideally by the type of their argument, so a Recurring Event can't be handed in; 302's exception for a Recurring Event in `created_again` (`core/src/event/scope.rs:614`) goes.
- **The window:** `opensWhole` and `asksScope`'s second clause (`src/lib/windowDialogs.svelte.ts`, `windowModel.svelte.ts`, `occurrenceIdentity.ts`) go; the Asks First dialog's "Open" goes with it, the rest of that dialog with 317.

Spec: "Creating and editing Events". ADRs 0020, 0024. Layout: "By phase", 315.

**Blocked by:** 304

**Status:** done

**Effort:** S

- [x] `edit_event` and `reschedule_event` can't be handed a Recurring Event (by type, or refused with a test through the core interface)
- [x] The tests 304 switched off `until ticket 315` deleted with the feature
- [x] `opensWhole`, `asksScope`'s second clause and the Asks First dialog's "Open" gone (window tests)

## Comments

2026-12-26 (from the 304 decisions): `a_recurring_event_opened_whole_goes_ahead_with_the_fingerprint_of_its_details` (`core/tests/stale_reads.rs`) still names the Event Fingerprint, gone in 304; if a switched-off test is switched on here rather than deleted, rename it (the user, 2026-12-26).

2026-12-26 (implementation): Started from commit 68eee8f.

Decision, for review: **refused, not by type.** An Event Entry ID names a Recurring Event or not by what is stored, which can change after the read (a sync, an edit making it repeat), so no type of the argument can hold it. `edit_event` (`core/src/event/scope.rs`, behind `Core::edit_event` and `Core::reschedule_event`) refuses an Event read as a Recurring Event, current, changed or deleted since (`AsRead::read_a_recurring_event`, `core/src/event/mod.rs`), as `CoreError::OccurrenceNotFound`, the refusal it already gave an identity with a recurrence ID: one rule, "not something a change as a whole takes". One read as a single Event that repeats now stays a Stale Edit refused as changed. Strongest con: `OccurrenceNotFound` reads "the event no longer has that date" in the window, which doesn't describe the case; the window never hands one now, so only a bug would show it. A new variant would name it exactly but adds an error the window never meets.

What was built: the Recurring Event branch of `edit_event` goes, with `created_again`'s exception for a Recurring Event (the refusal is in `edit_event` now, before it). In the window `asksScope` (`src/lib/windowDialogs.svelte.ts`) asks by Event Kind alone, `marks` (`src/lib/windowModel.svelte.ts`) marks the identity selected alone, `opensWhole` (`src/lib/occurrenceIdentity.ts`) is gone, and the Asks First dialog loses "Open" (its `onopen`, the `undo.ask.open` text); the rest of that dialog goes with 317.

Tests: the two switched off `until ticket 315` (`core/tests/stale_reads.rs`) are deleted; `a_recurring_event_handed_whole_is_refused_as_read_now_changed_or_deleted` tests the refusal, writing nothing, for an edit and a move. Twelve core tests changed a series through `edit_event` (as setup, or as the change tested); they change it through "All events" from its first Occurrence now, by the support helpers `edit_all` and `reschedule_all` (`core/tests/support/mod.rs`); `editing_the_whole_recurring_event_takes_its_exceptions_along_or_removes_them` is renamed `editing_all_events_takes_their_exceptions_along_or_removes_them`. Window: "an edit of a Recurring Event opened whole asks nothing" became "… asks the Scope Prompt, even by its ID alone"; the single-Event save test uses the single sample; "marks" tests `marks` itself; the Asks First tests check there is no "Open".

Where the rule "No Recurring Event is opened whole" applies: `edit_event`/`reschedule_event` refuse one (above); the window's Scope Prompt, grid mark and Asks First dialog follow it (above). Left as they are, outside the ticket: `Core::occurrence_details` still reads a Recurring Event by its ID alone (the first `OccurrenceDetails` sample is one, `core/src/typescript.rs`), and `Core::delete_event` still deletes one whole by its ID alone. `GLOSSARY.md`'s Occurrence Identity ("… or a Recurring Event opened whole") and Stale Edit ("an Event opened whole is its own Event Entry alone") still name the reading by ID alone; no box asks to change them, for the review to decide.

New terms (code only): `AsRead::read_a_recurring_event`; the test helpers `edit_all`, `reschedule_all`, `first_occurrence`.

Conformance Breaches: none.

2026-12-26 (the user, on the decision above): the refusal is a bug, not "no such date", so it gets an error of its own. Kept: the check by what was read (the Snapshot), not by the Event Kind the window hands back, which the core never reads and can't check; and inside the Database Transaction, where the Stale Edit reads it anyway. Built: `CoreError::Bug(&'static str)` (`core/src/error.rs`), a call the window never makes while it works right, its fixed text naming which; it crosses to the window as `ErrorCode::Internal` ("something went wrong inside FreeCal; the log has the details", `error.internal`), writing an `error` Log line with the text as it does (`From<CoreError> for ErrorCode`). `edit_event` gives it for an Event read as a Recurring Event and for an identity with a recurrence ID, both formerly `OccurrenceNotFound`; `an_occurrence_of_a_rule_handed_as_an_event_is_refused_as_a_bug` (`core/tests/stale_reads.rs`) tests the second. The Log line, fixed text and no untrusted content, needs no test (ADR 0021, "Tested"). Terms approved by the user (code only): `CoreError::Bug`, `ErrorCode::Internal`.

2026-12-26: Review of 68eee8f..1b3f91a.

- Fixed: the layout plan's 315 note still named `OccurrenceNotFound` for the refusal; it names `CoreError::Bug` and `ErrorCode::Internal` now.
- Fixed: the `error` Log line of a bug was written only in `From<CoreError> for ErrorCode`, so a caller of `CoreError::code` (the Sync Status, the sender, the shell's startup) would cross a bug without it; `CoreError::code` writes it now, where every error crosses. Strongest con: a function that reads like a getter writes a Log line, twice if called twice on one error.
- Fixed: no test held "one read as a single Event that repeats now stays a Stale Edit refused as changed", which the `debug_assert!` in `edit_event` leans on; `a_single_event_that_repeats_since_its_read_is_refused_as_changed` (`core/tests/stale_reads.rs`) tests it for an edit and a move with "Save mine anyway", writing nothing.
- Fixed: comments the change made untrue: `editEvent` in `src/core/CoreApi.ts` (a Recurring Event "changes as a whole" and is refused as changed), the comment in `an_exception_made_at_the_occurrence_refuses_each_change` ("as not found"), `Opened::changes_alone`'s doc ("whose change writes its Exceptions too"), `WindowDialogs.reschedule`'s "a single Event or an Exception" (an Exception asks the Scope Prompt), `edit_all`'s "the only change to a Recurring Event as a whole"; `edit_event`'s "the window never hands" names what holds it (`asksScope`); the Asks First dialog's header comment rewrapped.
- Fixed: the test of a Recurring Event handed whole matched its cases by string with a `_` arm that took any typo as "deleted"; each case is matched, the rest `unreachable!`.
- Declined: a Recurring Event deleted since whose read is no longer at hand (`AsRead::Deleted { read: None }`) is refused as deleted, not as a bug: nothing stored says it was one, and it writes nothing either way. Strongest con: the one rule has a case it can't tell.
- Declined: one helper for "repeats and has no recurrence ID" (`read_a_recurring_event`'s closure, `Loaded::pair_with_server`, `store/check.rs`): they run over three types (`UidEvent`, `ImportedEvent`, stored versions). Strongest con: the check is written three times.
- Declined: moving the lookup of the read version onto `OccurrenceParts` (Feature Envy): one caller. Strongest con: a second caller would copy it.
- Declined: `edit_all` and `reschedule_all` sharing their two lines, the shared ADR wording in three docs, the setup in `an_exception_read_whole_…` not using `edit_all` (its draft needs the first Occurrence anyway), and the window test leaving `save`'s promise pending (it only checks the Scope Prompt opens). Strongest con: small repetition stays.
- Declined: the layout plan's Selection Key line (ticket 221, "or none when a whole Event was") is a done ticket's record, not this ticket's.
- Decision, for review: **`CoreError::Bug` and ADR 0021.** A bug is shown in the window as "something went wrong inside FreeCal" and also written as a Log line, where the ADR says every failure is reported by exactly one case; and it leaves FreeCal running, where the ADR says every panic stops FreeCal and rejects "stop only on a malfunction" for one rule for every bug. The code follows the user's decision above; the ADR isn't amended. Strongest con of keeping it: a second rule for bugs (one that FreeCal survives) beside the panic, and a Log line beside a shown failure, without an ADR saying when each applies. Amending ADR 0021 ("a call the core can refuse without harm is a `CoreError::Bug`, shown as internal, its text logged") would settle it.
- Follow-up: 321, No Recurring Event is read whole: `occurrence_details` and `Opened::occurrence_of` still answer a Recurring Event by its ID alone (the latter as `OccurrenceNotFound`, not as a bug), `delete_event` deletes one whole by it, and the docs and `GLOSSARY.md`'s Occurrence Identity and Stale Edit name a Recurring Event opened whole.
- New terms (code only, not yet approved): `AsRead::read_a_recurring_event`; the test helpers `edit_all`, `reschedule_all`, `first_occurrence`; the i18n key `error.internal` and its text "something went wrong inside FreeCal; the log has the details".

Conformance Breaches: none.

2026-12-26 (the user, on the decision for review above): a call the window never makes is a bug like any other, so FreeCal stops; ADR 0021 is amended ("A call the window never makes", and the rejected option "An error for a call the window never makes"). Built: `edit_event` (`core/src/event/scope.rs`) panics with a fixed text, for an identity with a recurrence ID and for an Event read as a Recurring Event, inside the Database Transaction, which is rolled back; the shell's panic hook writes the Log line and ends FreeCal. `CoreError::Bug`, `ErrorCode::Internal` and `error.internal` go (the terms approved before go with them, and the review's fix moving the Log line into `CoreError::code` with them). The tests, renamed `a_recurring_event_handed_whole_is_a_bug_as_read_now_changed_or_deleted` and `an_occurrence_of_a_rule_handed_as_an_event_is_a_bug`, take the panic by `panic_message` and check, on a Core opened again, that nothing was written. Where the rule applies: `edit_event`, behind `Core::edit_event` and `Core::reschedule_event`; the other ways in are 321's, rewritten for it: what decides is the read, so the details, which have none, refuse a Recurring Event by its ID alone as a stale identity, never as a bug.

Conformance Breaches: none.
