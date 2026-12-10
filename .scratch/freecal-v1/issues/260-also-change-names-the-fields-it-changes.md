# 260: "Also change …" names the fields it changes, is ticked at first, and carries no time

**What to build:** decided with the user on 2026-12-05. The scope question's checkbox "Also change the 3 events changed on their own" (`src/lib/ScopeDialog.svelte`, `scope.exceptionsToo` in `src/i18n/en.ts`) is not ticked at first, and ticked it also shifts an Exception's own time by as much as the changed Occurrence moved (`shifted_or_moved`, `core/src/event/rule.rs`, in `carry_exceptions`, `core/src/event/scope.rs`). Since 259 an Exception stays only where its original start does, so that shift would move, say, the Exception of Thursday to Friday.

- The checkbox is ticked at first, as Google Calendar applies a change of all events to their Exceptions.
- Ticked, each Exception with values of its own that stays takes the title, location and description the user changed; its own start and end stay. Not ticked, it keeps them all, as today.
- Its text names the fields the user changed, e.g. "Also change the title of the 3 events changed on their own", "Also change the title and location of …". A change of the time alone shows no checkbox.
- 258's checkbox reads "Remove the 3 events changed on their own that don't fit the new series" (changed 2026-12-08).
- An Exception whose recurrence ID names no Occurrence of the rule counts as having values of its own, so a change that leaves the timing counts it here (258, ADR 0022).
- `shifted_or_moved` goes where nothing else calls it.

Spec: US-42, US-43; "Recurrence". Layout: "By phase", P2, 260.

**Blocked by:** 259

**Status:** ready-for-agent

**Effort:** S

- [ ] A change of all events' title and time with the checkbox ticked: an Exception that stays, with its own title and time, takes the new title and keeps its start and end (test through the core interface, written first and failing)
- [ ] Not ticked, it keeps its title too
- [ ] The checkbox is ticked at first; its text, through `t`, names the changed fields among title, location and description; a change of the time alone shows none
- [ ] 258's checkbox has the new text
- [ ] A change that touches none of the title, location and description, such as one of the Calendar, the repeat rule or the time alone, counts no Exceptions for "Also change …" and doesn't show it (`exception_counts`, `event/scope.rs`)

## Comments

- 2026-12-05 (with the user): considered: an Exception that stays takes its Occurrence's new start and end too, which Google does for the start but not the end. Rejected: an Exception that keeps its Occurrence after a change of timing keeps the time the user gave it. Texts considered: one fixed text naming all three fields, which reads as if a field the user didn't change were overwritten; one saying "except their times". Strongest con, accepted: more texts to translate, one per combination of fields; and with the checkbox ticked at first, a user who corrects the series' title overwrites an Exception's own title without reading the question, which an Undo brings back.
- 2026-12-05 (with the user): no separate line for how many are removed: 258's checkbox says it, with the reason in its text.
- 2026-12-08 (with the user, grilling on broken server shapes): 258's checkbox text changed to "… that don't fit the new series" (Q37); Exceptions naming no Occurrence count among those with values of their own (Q35).
- 2026-12-10 (with the user, review of 258's decisions): "Also change …" shows today for a change of the Calendar or the repeat rule alone, though ticking it changes nothing: an Exception moves with its Recurring Event's Calendar, and has no rule of its own. It counts and shows only where the change touches a field an Exception takes from it when ticked; since this ticket keeps an Exception's own start and end, those are the title, location and description. Added here rather than to 258, as this ticket rewrites the step that knows the changed fields.
