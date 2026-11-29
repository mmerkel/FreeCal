# 229: A Local Store Malfunction stops FreeCal

**What to build:** ADR 0021, case 1, as amended on 2026-11-29: a Local Store Malfunction stops FreeCal. Ticket 225 built the rule it replaces, keeping the damage small, so its code that does what it can without the value goes. Ticket of 2026-11-29, from the grilling after the review of 225.

- The shell's panic hook (`log_panics`, `src-tauri/src/main.rs`) ends the process (`std::process::abort`) after its Log line, so every panic stops FreeCal; today a panic ends only its thread. The core's tests keep unwinding.
- Where a stored value doesn't read, the reader panics, with a message naming the Calendar ID, the Event ID and the field, through `logged()`, and no Event content. A value the user or the server gives stays an error returned, as today: only what the Local Store holds panics.
- Ticket 225's code that does what it can without a stored value goes: the rule left out of a resource sent (`rule_to_send`, `core/src/sync/caldav/resource/write.rs`), `LeftOut::UnreadableRule` (`core/src/ical/write/mod.rs`), a rule that doesn't build taken as no rule (`OccurrenceStarts::new` returning `Ok(None)`, `imported`'s `.ok()??`, `core/src/event/rule.rs`), and `CoreError::UnreadableRule` where it stands for a stored rule. `grep -rn "UnreadableRule\|UnreadableTime\|malfunction" core/src` finds the rest.
- SQLite reporting its file damaged (`SQLITE_CORRUPT`, `SQLITE_NOTADB`) stops FreeCal the same way.
- Runs next, before 226.

Spec: "Untrusted content". ADR 0021. `CODING_STANDARDS.md`, "Failures".

**Blocked by:** none

**Status:** done

**Effort:** S

- [x] A test of the shell finds that a panic ends the process after writing its Log line
- [x] The hostile-store tests of 225 (`core/tests/recurrence_scopes.rs`, `core/tests/events.rs`, `sync/caldav/resource/tests.rs`, `ical/write/tests.rs`) expect a panic naming the field, and the Local Store unchanged
- [x] A test finds that a rule the user enters that doesn't build is still an error returned, not a panic
- [x] The ticket comment lists each path of 225 removed

## Comments

Started from commit a854c86.

2026-11-29, implementation:

Decisions, for review:
- **Where a stored value is found unreadable: in the Local Store's Event-row reader**, not in each function that uses it. `event_fields` (`store/sql/mod.rs`) reads every column through `column`, and asks `EventFields::unreadable_field` (`event/when.rs`) whether the times (`start_at`, `end_at`, `start_zone`, `end_zone`) and the rule (`rrule`, as `rule::written` writes it) read; one that doesn't panics through `malfunction`, naming the field, the table, the row's ID and its Calendar's ID. One place gives the IDs every message needs, and every function working with stored fields meets only fields that read. Strongest con: every Event read builds its rule once more (a cost on wide range queries), and a row read but not used stops FreeCal too.
- **A rule that doesn't build is `CoreError::InvalidRepeat` wherever it is still met**: a rule an edit makes (an end date that stays before a start moved past it), or fields given to a writer without the Local Store. `UnreadableRule` goes whole. Strongest con: `InvalidRepeat`'s message ("needs an interval and a count of at least 1, and can't end before it starts") fits the moved end date only loosely.
- **`CoreError::UnreadableEventTime` stays**, for a time FreeCal made that doesn't read, a bug; no stored time reaches it any more. Strongest con: a second answer to a bug beside the panic; removing it would change the signature of every time function, more than this ticket's S.
- **The writers' tests build fields in memory, without a Local Store**, so `ical/write/tests.rs` and `sync/caldav/resource/tests.rs` check that `unreadable_field` names the field and that the write fails, rather than a panic; the panic and the Local Store unchanged are checked through the core in `core/tests/recurrence_scopes.rs`, `events.rs`, `recurring_events.rs` and `caldav_send.rs`. Strongest con: the box named the writers' test files for a panic.
- **The panic's message holds no `logged()` of its own**: it holds only IDs and fixed names, and the panic hook passes every panic's message through `logged()` (`panic_line`). Strongest con: the ticket named `logged()` for the message; a later message holding stored text must remember it is logged once, by the hook.

Paths of 225 removed:
- `rule_to_send` and its two `error` Log lines (`sync/caldav/resource/write.rs`): the CalDAV writer calls `rule::written` and fails on its error.
- `LeftOut::UnreadableRule` (`ical/write/mod.rs`) and the writer's match on `CoreError::UnreadableRule`.
- `OccurrenceStarts::new` returning `Ok(None)` and `OccurrenceStarts::expand` (`event/rule.rs`): `new` returns `InvalidRepeat` for a rule that doesn't build.
- `imported`'s `.ok()??`: one `.ok()?`, the reader's attempt, whose `None` keeps the rule in the Unimplemented Fields (commented as no failure).
- `CoreError::UnreadableRule` and `ErrorCode::UnreadableRule`, with the window's message (`src/i18n/en.ts`, `index.ts`).
- `UnreadableStoredTime` (`error.rs`) and its conversion to `UnreadableEventTime`: a stored recurrence ID or excluded date that doesn't read is the read's malfunction.

Where the rule now applies (`grep -rn "UnreadableRule\|UnreadableTime\|malfunction" core/src`, and the readers of stored Event fields):
- Event rows of `event` (`find_event`, `events_with_uid`, `shown_events_in`, `event_and_uid`, `current_event`, `all_event_fields`) and Journal Event Modifications (`read_journal_event_modifications`): `event_fields` panics.
- An Unsent Change's recurrence ID (`unsent_changes_of`): panics naming `unsent_change`.
- `recompute_instants` (`journal/mod.rs`): an Event whose time doesn't read kept its instants silently; the read now stops FreeCal, and `span`'s error is returned.
- SQLite's `SQLITE_CORRUPT` and `SQLITE_NOTADB`: `From<rusqlite::Error> for CoreError` panics, the one door every SQLite error passes through `?`.
- The shell's panic hook (`log_panics`) flushes the Log and calls `std::process::abort` after the default hook.
- Left: `readable` (`store/sql/mod.rs`) still skips rows of other tables with a value of another type (accounts, Sync Records, UIDs): a discard for ticket 226.

Tests: `a_panic_ends_the_process_after_its_log_line` (`src-tauri/src/main.rs`, a child process of the test binary); `a_malfunction_names_the_row_and_the_field` (`store/sql/mod.rs`); `a_damaged_local_store_file_stops_freecal` (`core/tests/local_store.rs`); `a_rule_an_edit_makes_that_doesnt_build_is_refused_not_a_stop` (`core/tests/recurring_events.rs`); the hostile-store tests renamed `…_stops_freecal`, through `panic_message` and `assert_malfunction` (`core/tests/support/mod.rs`); `a_rule_freecal_cant_expand_fails_the_send` split from `hostile_event_rows_send_valid_icalendar`. No test switched off or on.

New terms, for review: **Stored Row** (`StoredRow`, `store/sql/mod.rs`), a row of the Local Store named by its table, its ID and its Calendar's ID when one of its values doesn't read. **Local Store Malfunction** stays for review from 225.

Layout plan: a line for 229 added (`redesign-layout.md`). Ticket 187's comment notes that `LeftOut::UnreadableRule` is gone.

Conformance Breaches: none.

2026-11-29, discussion of the decisions:

Decision 1 approved. The check stays in the reader, since a use of a value can't tell a stored value from one an edit makes, and a Combined Event Key holds stored values itself. The double parse it costs, and the two places that say what reads, go in 231 (times) and 232 (rule), which parse the stored values once, when read.

Decisions 2 to 5 approved.

New terms: **Stored Row** approved, as it covers rows of `unsent_change` too, not only Event rows; **Local Store Malfunction** approved, capitalised as a term everywhere.
