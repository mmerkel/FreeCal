# 315: No Recurring Event is opened whole

**What to build:** From the Undo and Divergence decisions (2026-12-23, `.scratch/freecal-v1/undo-and-conflicts-decisions.md`), after 304 (which dropped the Event Fingerprint from `edit_event` and switched off the tests of a Recurring Event opened whole until this ticket). The Asks First dialog's "Open" was the only place that opened a Recurring Event by its ID alone (`opensWhole`), and so the only reason for a change to a whole Recurring Event through `edit_event` and `reschedule_event` (ADR 0020, "No Recurring Event is opened whole"). Takes over 305 (`wontfix` since 2026-12-25) and the whole-Recurring-Event part of 304. The series is still edited through "All events" from any Occurrence.

- **The core:** `edit_event` and `reschedule_event` take a single Event or an Exception alone, ideally by the type of their argument, so a Recurring Event can't be handed in; 302's exception for a Recurring Event in `created_again` (`core/src/event/scope.rs:614`) goes.
- **The window:** `opensWhole` and `asksScope`'s second clause (`src/lib/windowDialogs.svelte.ts`, `windowModel.svelte.ts`, `occurrenceIdentity.ts`) go; the Asks First dialog's "Open" goes with it, the rest of that dialog with 317.

Spec: "Creating and editing Events". ADRs 0020, 0024. Layout: "By phase", 315.

**Blocked by:** 304

**Status:** ready-for-agent

**Effort:** S

- [ ] `edit_event` and `reschedule_event` can't be handed a Recurring Event (by type, or refused with a test through the core interface)
- [ ] The tests 304 switched off `until ticket 315` deleted with the feature
- [ ] `opensWhole`, `asksScope`'s second clause and the Asks First dialog's "Open" gone (window tests)

## Comments

2026-12-26 (from the 304 decisions): `a_recurring_event_opened_whole_goes_ahead_with_the_fingerprint_of_its_details` (`core/tests/stale_reads.rs`) still names the Event Fingerprint, gone in 304; if a switched-off test is switched on here rather than deleted, rename it (the user, 2026-12-26).
