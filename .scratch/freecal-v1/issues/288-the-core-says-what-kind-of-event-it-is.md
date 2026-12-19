# 288: The core says what kind of Event it is

**What to build:** Split from 271 on 2026-12-19 (with the user). The core says of each Event and Occurrence what kind it is, its **Event Kind** (`EventKind`): single, Recurring Event or Exception, and the window asks it where it now works the kind out from a recurrence ID being empty or from `repeat`. Names stay Combined Event Keys until 271.

- **The kinds:** an Exception that changes alone and asks no Scope Prompt has the kind single: an Event of its own (`GLOSSARY.md`) and one that names no Occurrence of its rule (ADR 0022). The core already changes and deletes both alone and gives no `ExceptionCounts` for them; the window stops offering a choice of Occurrences whose answers don't differ. Deleting a Recurring Event still deletes an Exception that names none of its Occurrences (ADR 0022).
- **The interface:** `Event` and `Occurrence` get `kind: EventKind`; `Event::recurrence_id` goes, which the window only compared with null. `Event` gets `repeat_editable: bool`, whether the editor may change the repeat rule: a Recurring Event's or a single Event's, and an Exception's of its Recurring Event, but never a single-kind Exception's, as an Exception never becomes another kind of Event Entry (277). Regenerate the types.
- **The window:** Delete's choice of Occurrences (`EventDetails.svelte`, `recurring`), the History's note on single Occurrences, the editor's `repeatable` (`windowDialogs.svelte.ts`, `startEditing`), and whether Save, a drop and Delete ask the Scope Prompt follow the Event Kind. An Occurrence of a single-kind Exception asks none, also with its Recurring Event in view.

Spec: "Recurring Events", "Event details". ADR 0022. Layout: "By phase", 288.

**Blocked by:** 277

**Status:** done

**Effort:** M

- [x] The core says whether an Event Entry is an Exception of a Recurring Event; the window no longer asks whether a recurrence ID is empty, nor works a kind out from `repeat`
- [x] An Exception that names no Occurrence of its rule, with its Recurring Event in view, asks no Scope Prompt on Save, a drop or Delete, and is changed and deleted alone
- [x] A single-kind Exception's editor offers no repeat rule; a Recurring Event whose rule the editor can't show, such as an hourly one, still asks which Occurrences Delete deletes
- [x] `Event` has no `recurrenceId` in `src/core/types.generated.ts`

## Comments

Started from commit 61ff981.

Built (2026-12-19):

- Core (`core/src/event/mod.rs`): `EventKind` (`single`, `recurringEvent`, `exception`) on `Event` and `Occurrence`; `Event::recurrence_id` gone; `Event::repeat_editable`. `Opened::kind` gives an Opened Event's kind, `Loaded::kind_of_exception` and `Loaded::kind_among` an Exception's: single when it names no Occurrence (which covers one without its Recurring Event, or with a rule FreeCal can't read). The grid read finds the named Occurrences of a UID's Exceptions once (`slots`), so the rule is walked once per UID, not per Exception. `Opened::delete` and `to_event` follow the kind; `Opened::names_no_occurrence` went, its only readers were these two.
- Window: Delete's choice (`EventDetails.svelte`, `recurring`) is `kind !== 'single'`, so an hourly Recurring Event still asks; the History's note shows for a `recurringEvent`; the editor's `repeatable` is `repeatEditable`; Save asks the Scope Prompt unless the edited Event is single (`eventKind` in the editor's state); a drop asks unless the grid's Occurrence is single (`onreschedule` carries the kind).
- Tests: core `each_event_says_its_kind_and_whether_its_repeat_rule_can_change` (`recurrence_scopes.rs`); window: an hourly Recurring Event's Delete asks, and a single-kind Exception with its Recurring Event in view edits (no Repeat), deletes and moves alone without asking (`App.events.test.ts`, replacing "an Exception edits without a repeat, and Delete still asks"). Tests that read an Exception's stored recurrence ID from `Event` read it through the test helper `stored_recurrence_id` (`core/tests/support/mod.rs`), from the key, until 271.

Departure from the layout plan, recorded there: the kind of a dropped Occurrence comes from the grid (`gridDrag.ts`, `CalendarGrid.svelte`, `App.svelte`), and the editor's state keeps the kind for Save.

Decision, approved by the user 2026-12-19: an Exception of a Recurring Event whose rule the editor can't show (hourly) is now `repeatEditable`, as the ticket's rule says, so its editor shows the Repeat field as the Recurring Event's own editor already did; before, it showed none. Strongest con: a user who picks a rule there replaces the hourly rule of the whole Recurring Event from an Exception, where before the field was hidden.

New terms (code only): `EventKind` and `repeat_editable` as the ticket has them; `Opened::kind`, `Loaded::kind_of_exception`, `Loaded::kind_among`; `kindOf` (`gridDrag.ts`); the editor state's `eventKind`; the test helper `stored_recurrence_id`.

Switched-off tests: none switched off or on.

Conformance Breaches: none.

2026-12-19: Review of 61ff981..6c9f9db.

- Fixed: no core test deleted through `Core::delete_event` by Event Kind. New `delete_follows_the_event_kind` (`recurrence_scopes.rs`): a single-kind Exception (naming no Occurrence) goes alone, and its Recurring Event takes it along (ADR 0022). Checked by breaking `Opened::delete`'s single branch.
- Fixed: the grid's drop and resize tests (`gridDrag.test.ts`) never carried a kind, so `toEqual` passed with `kind` undefined. Their Occurrences now carry one, and the expected `Reschedule` names it.
- Fixed: comments the new code made untrue. `Event::repeat` said an Exception shows its Recurring Event's rule (only one of the kind Exception does). `Occurrence::recurrence_id` said a single Event has none (a single-kind Exception with its Recurring Event keeps its own until 271). `Core::delete_event` read as "every Exception goes alone". `EventDetails.svelte`'s file doc, `recurring` and `ondeleteoccurrence` spoke of "an Exception of one" and "one of a Recurring Event". `EventEditor.svelte`'s `repeatable` said "an Exception can't". The Selection Key's doc (`windowModel.svelte.ts`) leaves out a single-kind Exception's recurrence ID. `WindowDialogs::reschedule` left out the empty recurrence ID.
- Fixed: `Event::kind` had no doc. `repeat_editable`'s "never" now names its enforcer, the trigger `event_entry_never_changes`.
- Fixed: `Loaded::kind_of_exception` repeated `slot_of`'s lookup. It now asks `names_no_occurrence`, so "names no Occurrence" is decided in one place for an opened Event. `kind_among` stays for the grid's once-per-UID slots.
- Declined: Save and a drop still test for an empty recurrence ID beside the kind (`windowDialogs.svelte.ts`). For Save it is whether an Occurrence is open: a Recurring Event opened as a whole has none and changes without asking. For a drop it narrows the type for the Scope Prompt's call. 271's `OccurrenceName` replaces both. Strongest con: until then the window decides the Scope Prompt in three spellings (Repeated Switches).
- Declined: a test of an Exception whose Recurring Event has a rule FreeCal can't read. A stored rule that doesn't read stops FreeCal (`an_exception_of_a_recurring_event_whose_rule_doesnt_read_stops_freecal`), so the core interface can't build that case. Strongest con: the "rule FreeCal can't read" clause of `EventKind::Single`'s doc (after `GLOSSARY.md`) has no test.
- Declined: the grid read (`occurrences`) and `Opened::kind` work the kind out by separate code. They read different inputs, and the grid's walks each rule once per UID. Strongest con: a change to the rule must be made in both; `each_event_says_its_kind_and_whether_its_repeat_rule_can_change` compares them.
- Declined: in the grid read, a stored Exception missing from its UID's Exceptions falls back to single without a failure. The shape predates this ticket (`unsent_since`), and both come from one read of the store. Strongest con: a bug there would show the Event as single silently.
- Declined: the editor state's `eventKind`, where elsewhere the field is `kind`. `Open`'s own `kind` already holds the dialog's kind. Strongest con: two names for one field.
- Declined: the test helper `stored_recurrence_id` decodes the key's serialized form, and `answers.ts`'s `event()` works out a kind from `repeat`. Both are test scaffolding until 271. Strongest con: tests tie to the key's shape.
- Declined: `CoreApi.exceptionCounts`'s note on a `null` for an Exception naming no Occurrence. It is still true of the core.
- Decision, for review: spec "Event details" (`spec.md:309`) still says Delete asks "for an Event that repeats". A single-kind Exception belongs to its Recurring Event (ADR 0022) but now asks no choice. Proposed wording: "for a Recurring Event, or an Exception that changes one of its Occurrences". Approved by the user 2026-12-19 and written into the spec, with "an Exception that names none of them goes alone, ADR 0022". Strongest con: the spec has to define which Exception that is, a rule that until now lived only in ADR 0022.
- New terms: **Event Kind**, put to the user as glossary rather than the ticket's code only, since comments in the core, the grid, the dialogs and the layout plan speak of it as a concept; **single-kind Exception** (glossary, under Event Kind); the code-only ones the build listed (`EventKind`, `repeat_editable`, `Opened::kind`, `Loaded::kind_of_exception`, `Loaded::kind_among`, `kindOf`, `eventKind`, `stored_recurrence_id`), all still to be approved.

Conformance Breaches: none.

2026-12-19: New terms approved by the user: **Event Kind** with **single-kind Exception** (glossary, Internals, added to `GLOSSARY.md`), and code only `EventKind`, `repeat_editable`, `Opened::kind`, `Loaded::kind_of_exception`, `Loaded::kind_among`, `kindOf`, `eventKind`, `stored_recurrence_id`.
