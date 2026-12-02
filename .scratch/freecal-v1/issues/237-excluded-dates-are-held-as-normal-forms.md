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

**Status:** done

**Effort:** M

- [x] The rule's steps that take a recurrence ID take a `NormalForm` with its start; no `filter_map` or `Option` fallback over `start_of_id` is left in `rule.rs` or `excluded_dates.rs`
- [x] `ExcludedDates` holds Normal Forms; `readable` and `left_out_line` are gone, and no recurrence ID is left out of the Excluded Dates with a Log line
- [x] Cancelling an Occurrence of a floating and of a zoned Recurring Event, then splitting it ("this and following"), keeps the cancelled Occurrence cancelled on both sides, as today
- [x] The import and the comparison still key an Exception without its Recurring Event by its recurrence ID as obtained (tests in `core/tests/import_run.rs` and `comparison/tests.rs` pass unchanged or are reworded only)

## Comments

Started from commit b9b425f.

- 2026-12-02: implemented.
  1. Decision, for review: a Normal Form (`NormalForm`, `core/src/event/recurrence_id.rs`) exists only against a Recurring Event and holds its start, as the ticket says. Strongest con: an Exception without its Recurring Event is compared by another type than one with it (2).
  2. Decision, for review: that other type is one key for both, the Occurrence Key (`OccurrenceKey`, same file): the text of the Normal Form where the Recurring Event is known, otherwise of the recurrence ID as obtained. It is equal and ordered by that text alone, as before, so the comparison, the Undo, the import and the order of the written `VEVENT`s stay as they were. Strongest con: the type doesn't tell which of the two it holds, so a key made with the Recurring Event and one made without it compare without the compiler objecting.
  3. Decision, for review: a loaded Exception holds its Occurrence Key, and its Normal Form is computed where a step needs it, from the Recurring Event in hand, so no step handles a missing one. Strongest con: it is computed more than once per Loaded Event, where ADR 0012 says "computed once per Loaded Event".
  4. Proposed wording:
     - `GLOSSARY.md`, "Normal Form": drop "; without a Recurring Event, the recurrence ID as obtained" and add "Without a Recurring Event there is none."; "It exists only in memory" then needs "but for the excluded dates, which are stored in it", which was already so.
     - `GLOSSARY.md`, "Recurrence ID as obtained", last sentence: "Code compares it only by Occurrence, through its Occurrence Key (ADR 0012)."
     - `GLOSSARY.md`, Internals, **Occurrence Key**: "What the recurrence IDs of one UID are compared by: the Normal Form against their Recurring Event, or, without one, the recurrence ID as obtained."
     - ADR 0012: "exists only in memory, computed once per Loaded Event" becomes "is computed from the Recurring Event where it is needed, and stored only in the excluded dates".
- The rule's steps take the Normal Form by value, not `&NormalForm`: it is a start and a flag, and `Copy`. `start_of_id` is gone; the one parse of the text is `NormalForm::read`, which the Excluded Dates and the reading of a Recurrence ID use.
- Box 3 is the new test `a_split_keeps_the_cancelled_occurrences_of_both_sides_cancelled` (`core/tests/recurrence_scopes.rs`), for a start that came without a zone and one in another zone; it fails when either side of the split loses its Excluded Dates. Box 4: `core/tests/import_run.rs` is unchanged, and `comparison/tests.rs` changes only the key's type. The test that an unreadable recurrence ID is left out and logged went with that behaviour; two new ones in `excluded_dates.rs` hold that the Excluded Dates read back as written and that one that doesn't read fails them all.
- New terms: **Occurrence Key**, see 2. Place: glossary (Internals), as the comparison, the history, the import and the iCalendar writers use it.
- Switched-off tests: none turned off or on.
- Conformance Breaches: none
- 2026-12-02 (with the user): decisions 1 and 3, the wording of 4 and the term Occurrence Key approved; `GLOSSARY.md` and ADR 0012 follow. Decision 2 is open: the user asked whether the key should be an enum.
- 2026-12-02 (with the user): decision 2 approved, the Occurrence Key stays text. An enum of the Normal Form and the recurrence ID as obtained would only add a label: compared by text where one of the two has no Recurring Event, it is equal exactly where the text is. Keys made with and without the Recurring Event do meet in the Event Comparison, where a side has none; ticket 246 ends that.
