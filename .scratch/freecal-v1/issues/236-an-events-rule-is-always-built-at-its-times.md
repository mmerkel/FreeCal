# 236: An Event's rule is always built at its Event Times

**What to build:** from the grilling on the first P2 `/simplify` (with the user, 2026-11-30). An Event's Repeat Rule is built at its Event Times (232), but any code can set the times without building the rule again: `EventFields.times` and `EventFields.rule` (`core/src/event/times.rs`) are public fields. So the rule carries the times it was built at (`RepeatRule::built_at`, `core/src/event/rule.rs`), and its list of starts (`RepeatRule::starts`) takes the times again and checks them with a `debug_assert`, a check that only tests and debug builds make. Editing a Recurring Event's times from one Occurrence on (`core/src/event/scope.rs`, where it sets `new.times` and then builds the rule) sets them directly.

The invariant moves to the compiler:

- `EventFields`' times and rule are private to the type. They are set only through a constructor that takes both and builds the rule at the times, and through `EventFields::set_times`; they are read through getters.
- `RepeatRule::starts` takes no times; `built_at` and the `debug_assert` go.
- The direct writes in `scope.rs` (and any other found) go through the constructor or `set_times`.

Trade-off, chosen for consistency: every `EventFields { .., ..was.clone() }` literal in the core and its tests changes to the constructor or the setters, broad churn for an invariant the `debug_assert` already catches in tests.

Spec: "Untrusted content". ADR 0021.

**Blocked by:** 182

**Status:** done

**Effort:** M

- [x] No code outside `EventFields` can set an Event's times or rule without building the rule at those times (the fields are private)
- [x] `RepeatRule::starts` takes no times; `RepeatRule::built_at` and its `debug_assert` are gone
- [x] A test edits a Recurring Event's times from one Occurrence on and finds its Occurrences at the new times, as today

## Comments

Started from commit 2c8fc00.

- 2026-12-02: implemented.
  1. Decision, for review: the private fields are those of a type of their own, the Event Schedule, which an Event's fields hold as `schedule`, not of `EventFields` itself. Any code can replace an Event's schedule, but only by a whole one, whose rule is built at its times. Private fields in `EventFields` would have ended every `EventFields { .., ..was.clone() }` literal outside `event/times.rs` and the Event Comparison's `grouped` (`core/src/comparison/mod.rs`), which takes the fields apart without `..` so that a new Managed Field doesn't compile until it has a Field Group. Strongest con: one more type between an Event and its times, where the ticket asked for none.
  2. Decision, for review: an Event read from a file (`ImportedEvent`) holds an Event Schedule too, so that making an Event's fields of it neither fails nor builds the rule again. Its public field `times` became the getter `times()`. Strongest con: the ticket names only `EventFields`.
- What makes a rule returns an Event Schedule: the editor's rule (`rule_for`), a moved one (`rule_moved`), one ended before an Occurrence (`rule_until`) and a file's (`imported`), all in `core/src/event/rule.rs`. `RepeatRule::build` is called only by `EventSchedule`, but for a test of it.
- Box 3 is the test `moving_this_and_following_events_splits_the_recurring_event` (`core/tests/recurrence_scopes.rs`), which was there and passes unchanged. New test: `a_schedule_at_other_times_has_its_rule_built_there` (`core/src/event/rule.rs`).
- New terms: **Event Schedule** (new term), an Event's Event Times with, for a Recurring Event, its repeat rule built at them. Type `EventSchedule`, `core/src/event/schedule.rs`.
- Switched-off tests: none turned off or on.
- Conformance Breaches: none
- 2026-12-02 (with the user): decisions 1 and 2 approved; the term Event Schedule approved and added to `GLOSSARY.md`'s Internals.
- 2026-12-02: Review of 2c8fc00..af38cdc.
  - Fixed: what returns an Event Schedule was named for a rule. `rule_for`, `rule_moved` and `rule_until` (`core/src/event/rule.rs`) are `schedule_for`, `schedule_moved` and `schedule_until`, and the iCalendar reader's `read_rule` (`core/src/ical/read/mod.rs`) is `read_schedule`; 237 and the layout plan follow. `rule_from` keeps its name, as it returns the rule's text. Strongest con: the functions stay in `rule.rs`, so a call reads `rule::schedule_for`.
  - Fixed: "Only `EventSchedule` calls it" (`RepeatRule::build`) wasn't true, as a test called it. The test `a_rule_freecal_cant_expand_or_write_doesnt_build` goes through `EventSchedule::repeating`.
  - Fixed: the doc comment of `EventSchedule` gave "only this module builds a `RepeatRule`" as a reason for the invariant, which the compiler doesn't hold (`build` is open to `event/`). It names what does: the private fields, and that nothing there takes a built rule.
  - Fixed: the new doc comments said "schedule" on its own, which `GLOSSARY.md` avoids, and "Repeat Rule" where it has "repeat rule".
  - Fixed, in this comment: the test named for box 3 finds only an Exception at the new times. The one that finds plain Occurrences there is `moving_this_and_following_events_a_day_later_keeps_their_last_occurrence` (`core/tests/recurrence_scopes.rs`), also there before and unchanged. The box stays ticked.
  - Declined: "a rule's text, or none, at these times" is turned into an Event Schedule in both `EventSchedule::at` and `read_event_fields` (`core/src/store/sql/mod.rs`). A third constructor for two short matches isn't worth it, and the reader names the field that fails. Strongest con: two places to change should an Event Schedule get a third form.
  - Declined: `read_event_fields` builds the rule before it reads the title and the fields after it, so an Event Row with several unreadable fields may be reported by its rule instead of its title. It is still reported, and the order was never a promise. Strongest con: a small change the ticket didn't ask for.
  - Decisions for review: none. Follow-ups: none. New terms: none.
  - Switched-off tests: none turned off or on.
  - Conformance Breaches: none
