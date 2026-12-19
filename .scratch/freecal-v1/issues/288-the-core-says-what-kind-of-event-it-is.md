# 288: The core says what kind of Event it is

**What to build:** Split from 271 on 2026-12-19 (with the user). The core says of each Event and Occurrence what kind it is, its **Event Kind** (new term, code only, `EventKind`): single, Recurring Event or Exception, and the window asks it where it now works the kind out from a recurrence ID being empty or from `repeat`. Names stay Combined Event Keys until 271.

- **The kinds:** an Exception that changes alone and asks no Scope Prompt has the kind single: an Event of its own (`GLOSSARY.md`) and one that names no Occurrence of its rule (ADR 0022). The core already changes and deletes both alone and gives no `ExceptionCounts` for them; the window stops offering a choice of Occurrences whose answers don't differ. Deleting a Recurring Event still deletes an Exception that names none of its Occurrences (ADR 0022).
- **The interface:** `Event` and `Occurrence` get `kind: EventKind`; `Event::recurrence_id` goes, which the window only compared with null. `Event` gets (new term, code only) `repeat_editable: bool`, whether the editor may change the repeat rule: a Recurring Event's or a single Event's, and an Exception's of its Recurring Event, but never a single-kind Exception's, as an Exception never becomes another kind of Event Entry (277). Regenerate the types.
- **The window:** Delete's choice of Occurrences (`EventDetails.svelte`, `recurring`), the History's note on single Occurrences, the editor's `repeatable` (`windowDialogs.svelte.ts`, `startEditing`), and whether Save, a drop and Delete ask the Scope Prompt follow the Event Kind. An Occurrence of a single-kind Exception asks none, also with its Recurring Event in view.

Spec: "Recurring Events", "Event details". ADR 0022. Layout: "By phase", 288.

**Blocked by:** 277

**Status:** ready-for-agent

**Effort:** M

- [ ] The core says whether an Event Entry is an Exception of a Recurring Event; the window no longer asks whether a recurrence ID is empty, nor works a kind out from `repeat`
- [ ] An Exception that names no Occurrence of its rule, with its Recurring Event in view, asks no Scope Prompt on Save, a drop or Delete, and is changed and deleted alone
- [ ] A single-kind Exception's editor offers no repeat rule; a Recurring Event whose rule the editor can't show, such as an hourly one, still asks which Occurrences Delete deletes
- [ ] `Event` has no `recurrenceId` in `src/core/types.generated.ts`
