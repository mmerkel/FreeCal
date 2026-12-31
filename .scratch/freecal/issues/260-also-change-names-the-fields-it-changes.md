# 260: "Also change …" names the fields it changes, is ticked at first, and carries no time

**What to build:** decided with the user on 2026-12-05. The scope question's checkbox "Also change the 3 events changed on their own" (`src/lib/ScopeDialog.svelte`, `scope.exceptionsToo` in `src/i18n/en.ts`) is not ticked at first, and ticked it also shifts an Exception's own time by as much as the changed Occurrence moved (`shifted_or_moved`, `core/src/event/rule.rs`, in `carry_exceptions`, `core/src/event/scope.rs`). Since 259 an Exception stays only where its original start does, so that shift would move, say, the Exception of Thursday to Friday.

- The checkbox is ticked at first, as Google Calendar applies a change of all events to their Exceptions.
- Ticked, each Exception with values of its own that stays takes the title, location and description the user changed; its own start and end stay. Not ticked, it keeps them all, as today.
- Its text names the fields the user changed, e.g. "Also change the title of the 3 events changed on their own", "Also change the title and location of …". A change of the time alone shows no checkbox.
- 258's checkbox reads "Remove the 3 events changed on their own that don't fit the new series" (changed 2026-12-08).
- An Exception whose recurrence ID names no Occurrence of the rule counts as having values of its own, so a change that leaves the timing counts it here (258, ADR 0022). (changed 2026-12-11, review: "Also change …" counts an Exception that stays, this one too, only where ticking changes one of its values.)
- `shifted_or_moved` goes where nothing else calls it.

Spec: US-42, US-43; "Recurrence". Layout: "By phase", P2, 260.

**Blocked by:** 259

**Status:** done

**Effort:** S

- [x] A change of all events' title and time with the checkbox ticked: an Exception that stays, with its own title and time, takes the new title and keeps its start and end (test through the core interface, written first and failing)
- [x] Not ticked, it keeps its title too
- [x] The checkbox is ticked at first; its text, through `t`, names the changed fields among title, location and description; a change of the time alone shows none
- [x] 258's checkbox has the new text
- [x] A change that touches none of the title, location and description, such as one of the Calendar, the repeat rule or the time alone, counts no Exceptions for "Also change …" and doesn't show it (`exception_counts`, `event/scope.rs`)

## Comments

- 2026-12-05 (with the user): considered: an Exception that stays takes its Occurrence's new start and end too, which Google does for the start but not the end. Rejected: an Exception that keeps its Occurrence after a change of timing keeps the time the user gave it. Texts considered: one fixed text naming all three fields, which reads as if a field the user didn't change were overwritten; one saying "except their times". Strongest con, accepted: more texts to translate, one per combination of fields; and with the checkbox ticked at first, a user who corrects the series' title overwrites an Exception's own title without reading the question, which an Undo brings back.
- 2026-12-05 (with the user): no separate line for how many are removed: 258's checkbox says it, with the reason in its text.
- 2026-12-08 (with the user, grilling on broken server shapes): 258's checkbox text changed to "… that don't fit the new series" (Q37); Exceptions naming no Occurrence count among those with values of their own (Q35).
- 2026-12-10 (with the user, review of 258's decisions): "Also change …" shows today for a change of the Calendar or the repeat rule alone, though ticking it changes nothing: an Exception moves with its Recurring Event's Calendar, and has no rule of its own. It counts and shows only where the change touches a field an Exception takes from it when ticked; since this ticket keeps an Exception's own start and end, those are the title, location and description. Added here rather than to 258, as this ticket rewrites the step that knows the changed fields.
- 2026-12-11 (`/implement-redesign`): Started from commit 6dc3997.
- 2026-12-11 (`/implement-redesign`): done. New term (code only, new term): **`TakenFields`** (`event/scope.rs`), which of the title, location and description a change touches: the fields an Exception with values of its own takes with "Also change …". `ExceptionCounts` carries it as `taken`, so the core alone decides what the change touches and the Scope Dialog only picks the text; `stay` counts none where it touches none. The Scope Dialog picks one of seven texts (`scope.exceptionsToo.<fields>` in `src/i18n/en.ts`) from a table keyed by the three flags, which the compiler checks for all eight cases. `carry_exceptions` no longer moves an Exception's time; one at its Occurrence's time still moves with it, as before. The core test of the shift that kept an Exception's length (`exceptions_too_keep_their_length_where_the_shift_would_end_them_before_they_start`) went with `shifted_or_moved`. 258's checkbox already had the new text (its ticket); its test asserts it. The core tests were written before the code; with the old time shift put back they fail (both tests of "Also change …" ticked).
  Conformance Breaches: none.
- 2026-12-11 (`/code-review-redesign`): Review of 6dc3997..b61795e.
  - Fixed: no core test had an Exception with both a title and a time of its own (boxes 1 and 2); `an_exception_with_its_own_title_and_time_takes_the_title_only_when_ticked` (`core/tests/recurrence_scopes.rs`) checks that, ticked, it takes the new title and, not ticked, keeps its own, and keeps its start and end either way.
  - Fixed: the Scope Dialog had no test that a change touching none of the title, location and description shows no "Also change …" where Exceptions stay (`ScopeDialog.test.ts`).
  - Fixed: the counts for the Scope Prompt (`exception_counts`, `event/scope.rs`) built the change a third time to learn the fields it touches, under a comment claiming "every scope" with nothing named that enforces it; they now learn the fields once, before counting, and the comment names what holds it: `Changes` holds no scope.
  - Fixed: the comment in `carry_exceptions` said "only those counted take them", which no longer matched the check beside it.
  - Fixed: the doc comment of the test helper `counts` had slid onto the new constant `NONE_TAKEN`; each has its own again, and `counts`' names its `taken`.
  - Declined: the Scope Dialog picks the text by a string key built from the three flags (Primitive Obsession). The `Record` over the template type makes the compiler check all eight cases; a nested lookup would check no more. Strongest con: a fourth field the Exception takes would change the key's shape everywhere.
  - Declined: a change of the time alone could count as a change of the title where the editor's draft is cleaned (`into_managed_text`) and the stored title isn't. Stored titles, locations and descriptions are already managed text (the Store Check's `managed_text_without_controls`, `store/check.rs`). Strongest con: the Store Check runs only in debug builds, so a hand-edited Local Store could still show it.
  - Declined: a test that moves the series' start and checks that an Exception keeps its own start. A change of the start ends every Exception's Occurrence (259, ADR 0022), so none stays to keep it. The moved Exception in the existing tests keeps its own start of 20:00 instead.
  - Decision, for review (decided below): an Exception that stays and differs from its Recurring Event only by its time, or names no Occurrence of the rule, counts in "Also change the title of N events …", though ticking changes nothing for it: its title is the series' and follows either way (`has_values_of_its_own`, `exception_counts`). With `yoga_with_exceptions`, a change of the title alone shows "Also change the title of the 2 events …" for one renamed Exception and one moved. The alternative is to count only Exceptions whose own value is among the fields the change touches. Code left as it is, since ADR 0022 and 258 count by "values of their own". Strongest con: the number overstates what the checkbox does.
  - New terms: **`TakenFields`** (code only, as above), still to be approved. "Also change …", the checkbox's text, names it in doc comments as a quotation, not a term.
  Conformance Breaches: none.
- 2026-12-11 (with the user): the review's decision goes the other way. "Also change …" counts an Exception that stays only where ticking changes one of its values: one of the touched fields differs from its Recurring Event's and from the new value (`Changes::differ_when_ticked`, `event/scope.rs`, new term, code only). The step that carries the Exceptions over takes the touched fields for every Exception where ticked, as that changes only those counted; `TakenFields::any` goes. ADR 0022 is amended to match. Strongest con, accepted: the count no longer counts "values of their own" in general, so an Exception moved or described on its own, but not renamed, isn't named by a change of the title.
  Conformance Breaches: none.
