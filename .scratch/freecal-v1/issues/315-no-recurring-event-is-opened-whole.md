# 315: No Recurring Event is opened whole

**What to build:** From the Undo and Divergence decisions (2026-12-23, `.scratch/freecal-v1/undo-and-conflicts-decisions.md`), after 304 (which dropped the Event Fingerprint from `edit_event` and switched off the tests of a Recurring Event opened whole until this ticket). The Asks First dialog's "Open" was the only place that opened a Recurring Event by its ID alone (`opensWhole`), and so the only reason for a change to a whole Recurring Event through `edit_event` and `reschedule_event` (ADR 0020, "No Recurring Event is opened whole"). Takes over 305 (`wontfix` since 2026-12-25) and the whole-Recurring-Event part of 304. The series is still edited through "All events" from any Occurrence.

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
