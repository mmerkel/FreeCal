# 283: The scope question says at most how many cancelled events come back

**What to build:** decided with the user on 2026-12-15. The scope question tells how many cancelled Occurrences a change can bring back, as a maximum the change itself gives, and no longer predicts how many show again.

- **Today:** "2 cancelled events come back" can be wrong. A weekly Event at 09:00 on five Mondays from 5 October, with 19 October and 2 November cancelled, made all-day and shortened to two Occurrences in one edit, says two, though the new series ends on 12 October. The step that shapes the changed Recurring Event (`Loaded::reshape`, `core/src/event/scope.rs`) guesses from "the same frequency and interval" whether one shows again.
- **The texts** (`src/i18n/en.ts`, `scope.cancelledBack`): "1 cancelled event may come back"; "Up to {count} cancelled events come back".
- **The count:** where the change is to the start (its day, its time, its time zone, or to or from all-day), every Excluded Date the change drops whose Occurrence the old rule gave. A change of the repeat rule alone counts none: it drops an Excluded Date only where the changed series has nothing at that start, so nothing comes back. The condition on frequency and interval goes. An Excluded Date that named no Occurrence still isn't counted, as the user never saw a cancelled event there.
- **The name:** `cancelled_back` becomes `cancelled_back_at_most` (`ScopeExceptions`, `Reshape`; `cancelledBackAtMost` in TypeScript, generated), the most cancelled Occurrences that can come back.
- **What stays:** which Excluded Dates a change drops (ADR 0022).

This changes 259's decision 3 as settled on 2026-12-10: where one edit changes the start and the repeat rule, an Occurrence the new rule leaves out is counted too. Strongest con: there the line can warn of events that don't come back.

Spec: US-42, US-43; "Recurrence". ADR 0022. Layout: "By phase", P2, 283.

**Blocked by:** none

**Status:** ready-for-agent

**Effort:** S

**Version:** unassigned

- [ ] The example above counts two, and the window says "Up to 2 cancelled events come back"; for one, "1 cancelled event may come back"
- [ ] A change of the repeat rule alone counts none: the same series only shortened to two Occurrences (counts two today; test written first and failing), and one made every other week
- [ ] A change of the time and of the frequency or interval in one edit counts each cancelled Occurrence it drops (counts none today; test written first and failing)
- [ ] An Excluded Date that named no Occurrence isn't counted (`only_cancelled_occurrences_that_show_again_are_counted_as_coming_back`, `core/tests/recurrence_scopes.rs`, renamed to say a maximum)
- [ ] "This and following events" counts only those from the changed Occurrence on
- [ ] `cancelled_back` is `cancelled_back_at_most` everywhere, the generated TypeScript included, and the comments on `ScopeExceptions` and `Loaded::reshape` say a maximum

## Comments

- 2026-12-15: From the review of 278. Strongest con: it corrects a number only a rare edit gets wrong.
- 2026-12-15 (with the user): rewritten. Matching each cancelled Occurrence to one of the changed series (by day, by the days moved, by position) was weighed and dropped as too complicated: the changed series doesn't say which Occurrence is a cancelled one come back. Approved, code only: `cancelled_back_at_most`.
- 2026-12-15 (with the user): a change of the repeat rule alone counts none. Weighed and dropped: "2 cancellations will be removed", always exact and without a condition, but it doesn't say that cancelled events may show again.
