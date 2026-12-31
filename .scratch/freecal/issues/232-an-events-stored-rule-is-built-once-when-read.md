# 232: An Event's stored rule is built once, when read

**What to build:** follow-up to 229, decision 1, after 231, which does the times. Today the Local Store's Event-row reader builds an Event's rule only to check it (`rule::written` in `EventFields::unreadable_field`, `core/src/event/times.rs`), then hands on the text, and each use builds it again (`rule::written`, `rule::span`, `OccurrenceStarts::new`, `core/src/event/rule.rs`): every rule is built twice on each read, a cost on wide range queries.

- The reader builds the rule with its excluded dates once and hands it on built, beside the text the writers send unchanged; a rule that doesn't build stops FreeCal as today (`malfunction`).
- `unreadable_field` goes, the parse in the reader being the whole check.
- Every read of an Event Row takes the full read, including finding an Exception by its recurrence ID among the rows of its UID (`Opened::load`, `core/src/event/mod.rs`): no partial reader of some fields is added, so one place says what reads (discussion of 2026-11-29). Building a rule doesn't expand it; expanding stays with the uses that need Occurrences.
- The uses take the built rule and no longer fail on a stored one. A rule an edit makes that doesn't build stays `InvalidRepeat`, returned (229's test `a_rule_an_edit_makes_that_doesnt_build_is_refused_not_a_stop`).
- The writers' tests (`ical/write/tests.rs`, `sync/caldav/resource/tests.rs`) that build a rule FreeCal can't expand in memory now build it through the reader's type, or go where the type makes them impossible; the ticket comment says which.

Spec: "Untrusted content". ADR 0021. `CODING_STANDARDS.md`, "Failures".

**Blocked by:** 231, 234

**Status:** done

**Effort:** M

- [x] The hostile-store tests of 229 for a rule or excluded dates (`core/tests/recurring_events.rs`, `core/tests/recurrence_scopes.rs`) still find FreeCal stopped, naming the field
- [x] No use of a stored Event's rule returns an error for the rule (`rule::written` and `rule::span` take the built rule)
- [x] A test finds a rule written back as the text stored, unchanged
- [x] A rule an edit makes that doesn't build is still `InvalidRepeat`

## Comments

Started from commit 69e8416.

Done. An Event's rule is now a **Repeat Rule** (new term; `RepeatRule`, `core/src/event/rule.rs`): the text as stored, with the rule built from it at the Event's Event Times. The Local Store's Event-row reader builds it once (`event_fields`, `core/src/store/sql/mod.rs`) and stops FreeCal through `malfunction(…, "rrule")` when it doesn't build; `EventFields::unreadable_field` and `rule::written` are gone. The writers (iCalendar, the CalDAV resource, the Calendar History, the Change Journal and its hash) send `RepeatRule::text`, the text stored. `rule::span`, `occurrences_in`, `occurrence_at`, `gives_none`, `rule_from` and `repeat_of` take the built rule and no longer return an error. So do `Loaded::slot_of`, `of_its_own` and `has_values_of_its_own`, which could only fail through them. A rule an edit makes is built through the same `RepeatRule::build` and is `InvalidRepeat` when it doesn't build.

Decisions, for review:

1. **Decision, for review: the built rule sits beside public Event Times, kept in step by one setter.** `EventFields.times` stays a public field. A change to the times goes through `EventFields::set_times`, which builds the rule again at the new times; a rule whose UNTIL falls before the new first start is then `InvalidRepeat`. `RepeatRule::starts` has a `debug_assert` that the rule was built at the times it expands at. Strongest con: the compiler doesn't enforce it, and only the debug assertion catches a direct write to `times`, in tests. Making `times` private would touch every reader of an Event's times across the core, which is more than this ticket.
2. **Decision, for review: the excluded dates stay their own field, not inside the built rule.** COUNT, `rule_from` and `span` count cancelled Occurrences too, and cancelling an Occurrence changes the excluded dates without changing the rule. Folding them into the built `RRuleSet` would make each cancel build the rule again and the counting uses take them out again. Strongest con: it departs from the ticket's "builds the rule with its excluded dates", and each use still skips cancelled Occurrences itself.
3. **Decision, for review: the writers send the stored text unchanged.** `RepeatRule::build` refuses text with a character outside `[A-Za-z0-9=;,+-]`. So a text FreeCal used to tidy before writing, such as one with an `RRULE:` prefix or a space, no longer builds. Strongest con: such a stored rule now stops FreeCal instead of being tidied. No Local Store holds one (no legacy data), and the iCalendar reader never stored one.
4. **Decision, for review: setting an Event's times can fail.** `fields_over` (`core/src/event/mod.rs`) and `as_propagated` (`core/src/sync/caldav/resource/mod.rs`) now return `Result`. A floating Recurring Event pinned to a zone builds its rule again there, and a UTC UNTIL that falls before the first start in that zone is `InvalidRepeat`. Strongest con: Propagate and the import gain a failure path they didn't have.

Tests:

- Deleted `a_rule_freecal_cant_expand_is_an_unreadable_field_and_fails_the_write` (`ical/write/tests.rs`) and `a_rule_freecal_cant_expand_fails_the_send` (`sync/caldav/resource/tests.rs`). The type makes their case impossible: an Event in memory holds only a rule that built. What they guarded moved to two places:
  - `a_rule_freecal_cant_expand_or_write_doesnt_build` (`core/src/event/rule.rs`) builds the hostile texts through `RepeatRule::build`: a CRLF, an `RRULE:` prefix, a space, `FREQ=SOMETIMES`, a bad UNTIL, and an UNTIL before the start.
  - 229's hostile-store tests still find FreeCal stopped.
- Added in their place:
  - `a_rule_is_written_as_the_text_stored` and `a_rule_is_sent_as_the_text_stored` write `byday=MO,WE;FREQ=WEEKLY…` as stored.
  - `a_stored_rule_is_written_back_as_the_same_text` (`core/tests/recurring_events.rs`) renames the Event, then finds that text unchanged in the new Event Version and in the Journal Event Modification.
- Fixtures build a rule through `EventFields::with_rule` (tests only).

Switched-off tests: none turned off or on.

New terms: **Repeat Rule** (`RepeatRule`), an Event's rule text with the rule built from it at its Event Times.

Radicale: the CalDAV tests need Radicale 3.6 to 3.8.
- 3.5 rejects `floating_times::one_floating_end_of_a_new_version_gets_the_zone_of_the_other` with a 400, on the base commit too.
- 3.9 refuses the tests' `hosts = 127.0.0.1:0`.

This machine has no Radicale, so the suite and the hook ran with 3.8.3 in a throwaway venv through `FREECAL_RADICALE_PYTHON`.

Conformance Breaches: none.

The user approved decisions 1 to 4 (2026-11-30). Decision 4 found a bug from before 232, a pinned floating Recurring Event's UNTIL moving with the zone: ticket 235.

2026-11-30: Review of 69e8416..2069688.

- Fixed: the step that moves Exceptions with their Occurrences (`scope.rs`, after `rule::moved_original`) wrote an Exception's `times` directly, past `EventFields::set_times`; an Exception row holding a rule, which only a hostile Local Store has, kept a rule built at its old times, and the debug assertion in `RepeatRule::starts` fired. Both writes go through `set_times`; test `an_exception_holding_a_rule_moves_with_its_recurring_event` (`core/tests/recurrence_scopes.rs`), red before. Strongest con: such an Exception's rule can now be `InvalidRepeat` at its new times, refusing the edit.
- Fixed: three places built `EventFields` with the rule of other times (`Loaded::changed`, the result of the "this and following" edit, and an unchanged "this" edit of a Recurring Event, `scope.rs`). `changed` starts its new Event with no rule, which it sets below at the new times; the other two build `Edited` directly from the title and times they need. Strongest con: `Edited` is now built in two places besides `edited`.
- Fixed (Conformance): `RepeatRule::build` checked the characters and that the rule parses, but `Rule::parse` skips empty parts, so a stored `FREQ=DAILY;;COUNT=2` built and, since 232, was written as stored. `build` now also asks `Rule::well_formed` (`event/rule.rs`): parts `NAME=value`, none empty, no name twice, `COUNT` and `INTERVAL` digits only. The last two were written before 232 too. Cases added to `a_rule_freecal_cant_expand_or_write_doesnt_build`. Strongest con: a file or server whose rule repeats a part or signs its `COUNT` is now read without its rule (kept in the Unimplemented Fields, shown once), as one FreeCal can't expand; the import still tidies away empty parts.
- Fixed: `rule::rule_text` returned a Repeat Rule, not text; it is `rule::rule_for`. Strongest con: a rename in three call sites.
- Declined: `rule_moved` parses the text of a built rule again, and `rule_from` returns text (`event/rule.rs`). Both run only in an edit of "all" or "this and following", which builds a new rule anyway; the ticket is about the read. Strongest con: two forms of a rule in the edit path, and the type doesn't rule out a second parse.
- Declined: `RepeatRule::starts` takes the times it already holds as `built_at`. The parameter is the caller's claim that the assertion of decision 1 checks. Strongest con: unused in release builds.
- Declined: Propagate and the import failing with `InvalidRepeat`, an edit's error, for a server's rule. Decision 4, approved; 235 removes the failure path. Strongest con: until 235, a server's rule surfaces as the user's error.
- Decisions for review: none new; 1 to 4 approved.
- Follow-ups: none.
- New terms: **Repeat Rule** (`RepeatRule`), from the build. The review lists without a glossary term: to **build** a rule (parse it and prepare its starts at given Event Times; "a rule that doesn't build") and `RepeatRule::built_at`, the Event Times it was built at.

Conformance Breaches: one ended that `conformance.md` didn't list: a stored rule with an empty or repeated part, or a signed `COUNT` or `INTERVAL`, was written out as stored.

2026-12-02: The user approved **Repeat Rule** for the glossary; it is in `GLOSSARY.md`'s Internals.
