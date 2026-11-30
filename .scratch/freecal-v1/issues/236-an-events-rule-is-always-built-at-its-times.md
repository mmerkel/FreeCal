# 236: An Event's rule is always built at its Event Times

**What to build:** from the grilling on the first P2 `/simplify` (with the user, 2026-11-30). An Event's Repeat Rule is built at its Event Times (232), but any code can set the times without building the rule again: `EventFields.times` and `EventFields.rule` (`core/src/event/times.rs`) are public fields. So the rule carries the times it was built at (`RepeatRule::built_at`, `core/src/event/rule.rs`), and its list of starts (`RepeatRule::starts`) takes the times again and checks them with a `debug_assert`, a check that only tests and debug builds make. Editing a Recurring Event's times from one Occurrence on (`core/src/event/scope.rs`, where it sets `new.times` and then builds the rule) sets them directly.

The invariant moves to the compiler:

- `EventFields`' times and rule are private to the type. They are set only through a constructor that takes both and builds the rule at the times, and through `EventFields::set_times`; they are read through getters.
- `RepeatRule::starts` takes no times; `built_at` and the `debug_assert` go.
- The direct writes in `scope.rs` (and any other found) go through the constructor or `set_times`.

Trade-off, chosen for consistency: every `EventFields { .., ..was.clone() }` literal in the core and its tests changes to the constructor or the setters, broad churn for an invariant the `debug_assert` already catches in tests.

Spec: "Untrusted content". ADR 0021.

**Blocked by:** 182

**Status:** ready-for-agent

**Effort:** M

- [ ] No code outside `EventFields` can set an Event's times or rule without building the rule at those times (the fields are private)
- [ ] `RepeatRule::starts` takes no times; `RepeatRule::built_at` and its `debug_assert` are gone
- [ ] A test edits a Recurring Event's times from one Occurrence on and finds its Occurrences at the new times, as today
