# 237: Excluded Dates and the rule's steps take a Normal Form with its start

**What to build:** from the grilling on the first P2 `/simplify` (with the user, 2026-11-30). A Recurring Event's excluded dates are a set of recurrence-ID texts (`ExcludedDates`, `core/src/event/excluded_dates.rs`), and the rule's steps that take a recurrence ID take its text: whether an Occurrence is from a split on (`is_from`), the rule from or until a split (`rule_from`, `schedule_until`), the Occurrence at an ID (`occurrence_at`) and a moved Occurrence's original start (`moved_original`), all in `core/src/event/rule.rs`. Each parses the text again (`start_of_id`) and quietly gives nothing when it doesn't parse (`filter_map`, `?` on an `Option`), so a cancelled Occurrence can come back with no failure shown.

A second leak: a Normal Form made without a Recurring Event is the recurrence ID as obtained (`RecurrenceId::normal_form(None)`, `core/src/event/recurrence_id.rs`), possibly with a zone, naming no single start. Adding one to the Excluded Dates leaves it out with a Log line (`readable`, `left_out_line`, `excluded_dates.rs`), against ADR 0021.

The fix, one rule for every case:

- **decision, for review:** a `NormalForm` exists only against a Recurring Event and holds its start (`NormalForm::start`), parsed once. Where code takes the Normal Form without a Recurring Event today (the import's `rid`, `comparison/mod.rs`, `ical/mod.rs`, the reader and writer tests), it uses the Recurrence ID as obtained instead. `GLOSSARY.md`'s "Normal Form" then loses "without a Recurring Event, the recurrence ID as obtained"; propose the new wording to the user in the review. Con: the comparison keys an Exception without its Recurring Event by another type than one with it, so its maps need a key that is either.
- `ExcludedDates` holds `NormalForm`s; its `FromSql` reads each through the same parse, a stored ID that doesn't read being a Local Store Malfunction as today; `starts`, `readable` and `left_out_line` go, and so does `FromIterator`'s dropping.
- `is_from`, `rule_from`, `schedule_until`, `occurrence_at` and `moved_original` take `&NormalForm` and no longer re-parse; their callers in `scope.rs` and `event/mod.rs` pass the Normal Form they hold; `start_of_id` stays only where text is read.

Trade-off: it reaches `recurrence_id.rs`, `scope.rs`, `event/mod.rs`, the iCalendar writer and the Store's `FromSql`, which 187 and 189 build on; it runs before them so they are written against the stricter types.

Spec: "Untrusted content". ADR 0012. ADR 0021.

**Blocked by:** 236

**Status:** ready-for-agent

**Effort:** M

- [ ] The rule's steps that take a recurrence ID take a `NormalForm` with its start; no `filter_map` or `Option` fallback over `start_of_id` is left in `rule.rs` or `excluded_dates.rs`
- [ ] `ExcludedDates` holds Normal Forms; `readable` and `left_out_line` are gone, and no recurrence ID is left out of the Excluded Dates with a Log line
- [ ] Cancelling an Occurrence of a floating and of a zoned Recurring Event, then splitting it ("this and following"), keeps the cancelled Occurrence cancelled on both sides, as today
- [ ] The import and the comparison still key an Exception without its Recurring Event by its recurrence ID as obtained (tests in `core/tests/import_run.rs` and `comparison/tests.rs` pass unchanged or are reworded only)
