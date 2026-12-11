# 269: A scope edit walks each rule once, for every question it asks

**What to build:** from the fourth P2 `/simplify`. Since ticket 268, no step walks a Recurring Event's rule once per Exception or Excluded Date. A scope edit still walks the same rule once per *kind* of question. Each walk starts at the first Occurrence and can take up to `MAX_COUNTED` steps (50,000).

The old rule is walked by:
- `Target::of` (`rule::occurrence_at`, `core/src/event/scope.rs`) for the changed Occurrence;
- `Loaded::slots_of` (`core/src/event/mod.rs`) for the Exceptions;
- `Loaded::reshape` (`rule::given`) for the cancelled Occurrences that come back;
- for "This and following", `rule::schedule_until` to the split, and `rule::rule_from` again for a rule with a `COUNT` (`event/rule.rs`).

The changed rule is walked twice:
- `Loaded::reshape` (`rule::given`) for the Excluded Dates it carries;
- `Loaded::fates` (`rule::occurrences_at`) for the Exceptions.

The count for the Scope Prompt (`exception_counts`) runs `reshape` once per scope, so it repeats the walks that don't depend on the scope. For an hourly series that began years ago, one Save in "All events" or "This and following" takes about 5 to 8 full walks.

Each step asks each rule once: one walk up to the latest original start the step asks about, for the changed Occurrence, the Exceptions, the Excluded Dates and the split together. The answers are held in one value the step passes to `Target::of`, `reshape`, `fates` and `carry_exceptions`. The count for the Scope Prompt keeps the old rule's answers for both scopes. That value can also hold the Exceptions' slots, which `fates` and `carry_exceptions` now get as a bare map that any `Loaded` could have built (`Loaded::slot_among`). Holding them in it makes such a mix-up a type error ("Invariants" in `CODING_STANDARDS.md`).

Spec: "Untrusted content". ADR 0021. ADR 0022. Layout: "By phase", P2.

**Blocked by:** none

**Status:** needs-triage

**Effort:** S

- [ ] A scope edit and the count for the Scope Prompt walk the old rule at most once and the changed rule at most once, for every question they ask
- [ ] The Exceptions' slots reach `fates` and `carry_exceptions` only in a value built from the `Loaded` they belong to
- [ ] An "All events" and a "This and following" edit of an hourly Recurring Event that began more than five years ago, with Exceptions and Excluded Dates, finishes within a time a test sets near one walk per rule (test through the core interface, written first and failing)

## Comments

- From the fourth P2 `/simplify` (on b06860d..74cc0c3), from its efficiency and altitude reviews. Strongest con: one value that holds the answers to every question couples `Target::of`, `reshape` and `fates`, which now each ask what they need. The saving is a fixed number of walks per edit, never a walk per value, so it is felt only with series that began years ago.
