# 288: The core says what kind of Event it is

**What to build:** Split from 271 on 2026-12-19 (with the user). The core says of each Event and Occurrence what kind it is, its **Event Kind** (new term, code only, `EventKind`): single, Recurring Event or Exception, and the window asks it where it now works the kind out from a recurrence ID being empty or from `repeat`. Names stay Combined Event Keys until 271.

- **The kinds:** an Exception that changes alone and asks no Scope Prompt has the kind single: an Event of its own (`GLOSSARY.md`) and one that names no Occurrence of its rule (ADR 0022). The core already changes and deletes both alone and gives no `ExceptionCounts` for them; the window stops offering a choice of Occurrences whose answers don't differ. Deleting a Recurring Event still deletes an Exception that names none of its Occurrences (ADR 0022).
- **The interface:** `Event` and `Occurrence` get `kind: EventKind`; `Event::recurrence_id` goes, which the window only compared with null. `Event` gets (new term, code only) `repeat_editable: bool`, whether the editor may change the repeat rule: a Recurring Event's or a single Event's, and an Exception's of its Recurring Event, but never a single-kind Exception's, as an Exception never becomes another kind of Event Entry (277). Regenerate the types.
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
