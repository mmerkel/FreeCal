# 295: Deletes and counts made on a stale read are refused

**What to build:** From the grilling of ticket 291 (with the user, 2026-12-21), split from 294 for size. The deletes and the Scope Prompt's counts take the Occurrence Reference too, and are refused like the edits in 294, so no operation on an Occurrence goes ahead on a stale read.

- **The operations:** `delete_event`, `delete_occurrence`, `exception_counts` and `reschedule_exception_counts` (`core/src/lib.rs`) take the reference; the same order of checks as 294 (`EventNotFound`, then `ChangedSinceRead`).
- **The counts:** checked in their read, so the Scope Prompt never shows counts for an Occurrence changed since the user read it.
- **Deleting a whole Recurring Event** (`delete_event` on a Recurring Event or an Exception of the kind Exception) deletes every Exception it has, also one that arrived after the read, which no reference covers. Accepted (decided with the user, 2026-12-21): the user asked to delete the whole series, and one Undo takes it back. A test states it.
- **The window:** passes the reference through.

Spec: "Creating and editing Events". ADR 0021. Layout: "By phase", 295.

**Blocked by:** none

**Status:** done

**Effort:** M

- [x] Each of the four operations is refused with `ChangedSinceRead` after a change since the read, writing nothing (a core test per operation)
- [x] Deleting a whole Recurring Event deletes an Exception added after the read (a core test naming the decision)
- [x] The window hands back the reference it read for every delete and count

## Comments

2026-12-22: Blocked by 294 no more, with the user: 294's code is in place, and 294 stays open only for its test of a change to Unimplemented Fields only, which waits on 186. This ticket still builds on 294's Occurrence Reference.

Started from commit aa30d4c.

Implemented (Claude, 2026-12-22, user away):

- **Decision, approved by the user on 2026-12-22:** `delete_event` takes a reference whose identity has a recurrence ID, an Occurrence of the rule, and checks it at that Occurrence's version (its Recurring Event and the Exception at it, if any), then deletes the whole Recurring Event. The window deletes "All events" from the details of whichever Occurrence the user opened, so this is the reference it read. `edit_event` refuses the same reference with `OccurrenceNotFound` (ticket 294's decision 3). Strongest con: the two whole-Event operations treat one reference differently, and a delete from an Occurrence is refused because of an Exception at that Occurrence, which the deletion takes along anyway.
- The four operations check with `Opened::load_as_read` (`core/src/event/mod.rs`), and the counts and `delete_occurrence` then name the Occurrence with `Opened::occurrence_of`, as `edit_occurrence` does. `Opened::load_occurrence` lost its callers and is gone; its doc moved to `occurrence_of`. The counts are checked in their read, so the Scope Prompt never counts on a stale read.
- As ticket 294's decision 2 has it (the version first), the counts and `delete_occurrence` on an Occurrence read before its rule changed are now `ChangedSinceRead`, not `OccurrenceNotFound`: `an_identity_whose_occurrence_the_rule_no_longer_gives_is_gone` (`core/tests/event_ids.rs`) and `a_drop_on_an_occurrence_whose_rule_is_gone_now_is_refused` (`core/tests/recurrence_scopes.rs`) expect that now. Tests of a misnamed identity build one with `support::named_as_read`, tests of an Event deleted before with `support::unread`.
- Tests: `core/tests/stale_reads.rs`'s `Change` covers the four operations in every case of 294 (the switched-off `a_change_to_unimplemented_fields_only_refuses_each_change` too, still until 186); `deleting_the_whole_event_from_an_occurrence_read_is_refused_as_its_changes_are` and `deleting_a_whole_recurring_event_takes_an_exception_made_after_the_read_along` (box 2, with one Undo bringing it back). Each refusal test failed with the old check (`Opened::load`) in place. In the window, `windowDialogs.test.ts` and `App.events.test.ts` check each delete and both counts get the reference read.
- Switched-off tests: none turned off or on.
- New terms: none.
- Conformance Breaches: none.

Review of the decision (with the user, 2026-12-22): approved as built. An edit's draft carries the opened Occurrence's times, which `edit_event` would read as the Event's own, moving a series to that date; a delete carries no content, so the Occurrence it came from decides only which version is checked. The delete prompt has no scoped "all events" to match `edit_occurrence`'s, so "All events" reaches `delete_event` with the reference read. A scoped delete, to make the two match in the interface, was not chosen.

- 2026-12-22: Review of aa30d4c..1b0e989.
  - Fixed, looks wrong (the approved decision says the reference names "an Occurrence of the rule"): `delete_event` with a recurrence ID checked only the version, so an identity naming no Occurrence (a recurrence ID the rule doesn't give or in another form, one with a single Event's or an Exception's ID) deleted the whole Event. `event::delete_event` (`core/src/event/mod.rs`) now names the Occurrence as the changes to one Occurrence do: `OccurrenceNotFound`, writing nothing (`deleting_the_whole_event_by_an_identity_that_names_no_occurrence_is_refused`, `core/tests/stale_reads.rs`, failed before). This also makes `Core::delete_event`'s doc ("refused as `Core::edit_occurrence` refuses a change") and the docs of `Opened::load_details` and `Core::occurrence_details` ("the writes answer the same") true again.
  - Fixed, hard (ADR 0021, no failure silent): when the Scope Prompt's counts for a drag were refused, as `ChangedSinceRead` now refuses them, the grid put the Occurrence back and showed nothing, as `WindowDialogs::reschedule` (`src/lib/windowDialogs.svelte.ts`) asked for the counts outside the step that shows a failed move. The counts now fail as the move does (`#moveFailed`); `counts refused as changed since the read say why and reject, and ask nothing` (`windowDialogs.test.ts`) failed before, and the Cancel test checks that a cancelled move shows no failure. The gap was older than this ticket; the edit's counts and the deletes already showed theirs.
  - Fixed (Duplicated Code): loading an Occurrence as read, the version first and then the identity (294's decision 2), sat written out in `cancel_occurrence`, `exception_counts`, `edit_occurrence` and now `delete_event`; it is one function, `Opened::load_occurrence_as_read`. Strongest con: it brings back a function the ticket had just removed, under another name.
  - Fixed, hard (comments made untrue): `an_exception_made_at_the_occurrence_refuses_each_change`'s comment said no change to an Event as a whole is refused at an Occurrence, which `DeleteEvent` now is; `an_identity_whose_occurrence_the_rule_no_longer_gives_is_gone`'s doc (`core/tests/event_ids.rs`) now names the `ChangedSinceRead` it tests.
  - Fixed (Repeated Switches): `the_event_kind_handed_back_is_ignored` no longer lists every `Change` again to pick what to read; it pairs `OF_AN_EVENT` and `OF_AN_OCCURRENCE` with their reads. Strongest con: a function-pointer type alias in a test.
  - Declined (Mysterious Name): `Change` and `Change::make` (`core/tests/stale_reads.rs`) also cover the two counts, which change nothing. Renaming would touch every test name that says "each change", and the enum's doc says counts are in it. Strongest con: "make the counts" reads oddly.
  - Follow-ups: none.
  - New terms: `Opened::load_occurrence_as_read` (code only), named after `Opened::load_as_read`.
  - Conformance Breaches: none.

