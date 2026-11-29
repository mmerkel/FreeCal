# 232: An Event's stored rule is built once, when read

**What to build:** follow-up to 229, decision 1, after 231, which does the times. Today the Local Store's Event-row reader builds an Event's rule only to check it (`rule::written` in `EventFields::unreadable_field`, `core/src/event/times.rs`), then hands on the text, and each use builds it again (`rule::written`, `rule::span`, `OccurrenceStarts::new`, `core/src/event/rule.rs`): every rule is built twice on each read, a cost on wide range queries.

- The reader builds the rule with its excluded dates once and hands it on built, beside the text the writers send unchanged; a rule that doesn't build stops FreeCal as today (`malfunction`).
- `unreadable_field` goes, the parse in the reader being the whole check.
- Every read of an Event Row takes the full read, including finding an Exception by its recurrence ID among the rows of its UID (`Opened::load`, `core/src/event/mod.rs`): no partial reader of some fields is added, so one place says what reads (discussion of 2026-11-29). Building a rule doesn't expand it; expanding stays with the uses that need Occurrences.
- The uses take the built rule and no longer fail on a stored one. A rule an edit makes that doesn't build stays `InvalidRepeat`, returned (229's test `a_rule_an_edit_makes_that_doesnt_build_is_refused_not_a_stop`).
- The writers' tests (`ical/write/tests.rs`, `sync/caldav/resource/tests.rs`) that build a rule FreeCal can't expand in memory now build it through the reader's type, or go where the type makes them impossible; the ticket comment says which.

Spec: "Untrusted content". ADR 0021. `CODING_STANDARDS.md`, "Failures".

**Blocked by:** 231, 234

**Status:** ready-for-agent

**Effort:** M

- [ ] The hostile-store tests of 229 for a rule or excluded dates (`core/tests/recurring_events.rs`, `core/tests/recurrence_scopes.rs`) still find FreeCal stopped, naming the field
- [ ] No use of a stored Event's rule returns an error for the rule (`rule::written` and `rule::span` take the built rule)
- [ ] A test finds a rule written back as the text stored, unchanged
- [ ] A rule an edit makes that doesn't build is still `InvalidRepeat`

## Comments
