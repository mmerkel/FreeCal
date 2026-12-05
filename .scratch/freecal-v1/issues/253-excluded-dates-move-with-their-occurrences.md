# 253: Excluded Dates and Exceptions move with their Occurrences

**What to build:** from the review of 237; the fault is older. Moving a Recurring Event ("all events", "this and following events") moves each of its Excluded Dates and its Exceptions' recurrence IDs by as many days and hours as its first Occurrence moved (`moved_dates` and `moved_normal_form`, `core/src/event/rule.rs`). With a monthly or yearly rule the other Occurrences can move by another number of days, and the moved recurrence ID then names none.

Seen on 255442c: `FREQ=MONTHLY;COUNT=4` from 1 May 2026, 1 June cancelled, "all events" moved to 30 April. The rule now gives 30 April, 30 May, 30 June and 30 July. The Excluded Date became 31 May, so the cancelled Occurrence is back on 30 May, with no failure shown. With an Exception on 1 June instead (another title, at 12:00), the same move deletes it without a word (`carry_exceptions`, `core/src/event/scope.rs`), and 30 May shows the Recurring Event's own title and time; only an Undo brings back what the user changed.

An Excluded Date and an Exception follow their Occurrence to where the moved rule gives it. To settle in triage: what pairs an Occurrence before the move with one after it. Recommended: its place in the rule (the third stays the third), where only the time changed; where the repeat rule itself changes, as today by date.

Spec: "Untrusted content". ADR 0012. ADR 0021. Layout: "By phase", "Not scheduled", 253.

**Blocked by:** 257

**Status:** wontfix

**Effort:** M

- [ ] A monthly Recurring Event moved across the start of a month keeps its cancelled Occurrence cancelled, for "all events" and "this and following events" (test through the core interface, written first and failing)
- [ ] Its Exception keeps its own values and is an Exception of the moved Occurrence (test as above)
- [ ] The CalDAV sender pairs the Server Object's Exceptions with the moved ones by the same rule (`moved_with`, `core/src/event/mod.rs`), if 187 and 189 have left that step
- [ ] Daily and weekly rules move as today
- [ ] An Exception or Excluded Date whose Occurrence the new rule doesn't have is handled as today

## Comments

- From the review of 237. Strongest con: by place, a rule that skips months (the 31st) pairs Occurrences of different months after a move to the 30th, so a cancelled 31 August can become a cancelled 30 June.
- 2026-12-03 (with the user): runs after 257, which changes the types it moves. The decision to settle stays open.
- 2026-12-05 (with the user): wontfix, replaced by 259: nothing is moved any more; a change of the series' timing keeps an Exception or Excluded Date only where its original start still is an Occurrence, as Google Calendar does, and 258's question covers the Exceptions that go.
