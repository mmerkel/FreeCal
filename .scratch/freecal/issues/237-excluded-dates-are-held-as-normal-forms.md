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
- 2026-12-02: Review of b9b425f..255442c.
  - Fixed: the module doc of `core/src/event/recurrence_id.rs` still said Normal Forms exist only in memory, against `GLOSSARY.md` and ADR 0012; the excluded dates are stored in it.
  - Fixed: reading a recurrence ID's text made a Normal Form without a Recurring Event on the way (`original_of` through `NormalForm::read`), against decision 1. `original_of` now parses the text to its original start, and `NormalForm::read` takes that, refusing one with a zone. Strongest con: reading an excluded date also looks for a zone it can't have.
  - Fixed: the doc of `RecurrenceId` said recurrence IDs compare by their Occurrence Key only; the step that carries Exceptions along (`carry_exceptions`, `core/src/event/scope.rs`) compares their Normal Forms, as the Recurring Event is in hand.
  - Fixed: `moved_original` and `first_original` (`core/src/event/rule.rs`) return a Normal Form since this ticket and are now `moved_normal_form` and `first_normal_form` (`CODING_STANDARDS.md`, "Words"). Strongest con: the ticket names the old one.
  - Fixed: a loaded Exception's Occurrence Key was the field `key`, and local variables `key` shadowed or stood beside Combined Event Keys; they are `occurrence_key` and `named_key`.
  - Fixed: a comment in `exception_counts` (`scope.rs`) said no scope changes an Exception without its Recurring Event; a change to one reaches no other.
  - Fixed: ADR 0012's "Amendments" had no entry for the approved change.
  - Declined: an Exception's Normal Form is computed by the same call in four places (decision 3); a method on `Exception` would take the same argument and save nothing. Strongest con: nothing ties an Exception to its own Recurring Event's times.
  - Declined: `RecurrenceId::read(…).ok_or(OccurrenceNotFound)` in three places; 221 has these functions take a `RecurrenceId`. Strongest con: the repetition until then.
  - Decision, for review: `GLOSSARY.md`, "Recurrence ID as obtained", last sentence, approved as "Code compares it only by Occurrence, through its Occurrence Key (ADR 0012)", leaves out the comparison by Normal Form. Proposed: "Code compares it only by Occurrence, through its Normal Form or, where the Recurring Event may be missing, its Occurrence Key (ADR 0012)." Strongest con: longer, and the Occurrence Key's entry already says it is the Normal Form where there is one.
  - Follow-up: 252, an `EXDATE` or a recurrence ID in UTC misses an Occurrence in the hour skipped when the clocks go forward; 253, moving a monthly Recurring Event across the start of a month brings a cancelled Occurrence back; 254, stored Excluded Dates of another kind than the start cancel nothing. All three are older than this ticket; 252 and 253 were seen through the core interface.
  - New terms: none.
  - Conformance Breaches: none
- 2026-12-03 (with the user): the terms the review listed from the later tickets approved; recorded in 246 and 247.
- 2026-12-03 (with the user): the review's wording for "Recurrence ID as obtained" approved; `GLOSSARY.md` has it. No decision of this ticket is open.
