# 274: A benchmark of the grid's read

**What to build:** A benchmark that times the window's read of a range (`Core::occurrences`, `core/src/lib.rs:828`) on a large Calendar, run today and again after 275, so that 223 decides with numbers whether the read needs an index, an R\*Tree or rereading only what a change named. Decided with the user on 2026-12-13, from the discussion of 185 (`design/before-0.1:.scratch/freecal-v1/drop-without-roots.md`): the window keeps full reads, and they are measured.

- **The data:** a generated iCalendar file of about 20,000 Events over 5 years, about a tenth Recurring Events with some Exceptions, imported through the core as a user would. Importing keeps the benchmark independent of the schema, so the same program runs before and after 270, 272 and 275.
- **A history behind it** (decided 2026-12-13, review of the design): after the import, edits and Undos through the core give the Events about ten Event Versions each on average, some many more, so that the read meets old versions as a Local Store in use after 90 days does. An empty history would hide what the Version Spans cost.
- **The runs:** the read of a week around today and of a week 3 years back, and the read of the week around today right after an edit in it (the read the window makes after every change), each the median of repeated runs in a release build; the import's and the history's time too.
- **Run only when asked:** an ignored test (`cargo test -p freecal-core --release -- --ignored grid_read`), which prints its numbers; the checks don't run it.
- **The numbers** today's, with the commit and the machine, go into a comment in 223.

Spec: "Local Store". ADR 0023 (the two Current-Version Marks). Layout: "By phase", P2, 274.

**Blocked by:** none

**Status:** done

**Effort:** S

- [x] The data has a history of about ten Event Versions per Event before anything is timed
- [x] The benchmark runs only when asked and prints the times of the two reads, of the read after an edit, and of the import
- [x] Today's numbers in a comment in 223

## Comments

- Started from commit bb3ef04fd335eae948496d51db42ce286a9e17ac.
- **Decision, accepted by the user 2026-12-13:** the pre-commit check of switched-off tests (`.husky/switched_off_tests.py`) refused every `#[ignore]` not of the form `until ticket NN:`, so a test run only when asked couldn't be committed. It now also accepts `#[ignore = "benchmark: <why>"]`, only in a file `core/tests/benchmark_*.rs`, with tests in `.husky/test_switched_off_tests.py`. Strongest con: a second form of ignored test that no ticket ends; held to the benchmark files by their name only, so a test moved into such a file could hide there. The alternative, a benchmark switched on by an environment variable, would have kept the check as it was but run the benchmark's file's setup in every `cargo test` and not answered to the ticket's `--ignored` command.
- Built: `core/tests/benchmark_grid_read.rs`, test `grid_read`. The data is generated with a fixed seed (one Calendar, 18,000 single Events, 2,000 Recurring Events, 3,563 Exceptions over 5 years, in UTC, Berlin's time and all-day), imported, imported again 7 times with other titles, the last import taken back with Ctrl+Z and redone, then 200 Events edited 20 times each: 10.2 Event Versions per Event. It prints the counts, the import's and the history's time, and the medians of 21 runs of each read. It writes its numbers straight to stdout, so they show without `--nocapture`. It takes about 50 s.
- The numbers are in 223's comments.
- Switched-off tests: none switched off or on.
- Conformance Breaches: none.
- 2026-12-13: Review of bb3ef04..c471cb9.
  - Fixed: the week 3 years back was 3 weeks into the data (first day 2023-09-04), so it had 141 Occurrences against 762 around today and its time said more about the data's edge than about reading further back. The data now runs 2022-01-03 to 2027-01-04: the week 3 years back is almost 2 years in (634 Occurrences), today's week has a quarter year to come (703). Run again; the numbers in 223's comment replaced, with a note.
  - Fixed: comments that claimed more than the code: the Exceptions go to the daily and weekly Recurring Events whose index is a multiple of 3 (not every third of them), one in ten of the weekly and monthly ones has no end (not one in ten of all), and the constants' first comment named three things but was on one; 223's comment follows.
  - Fixed: "history" on its own (`GLOSSARY.md` avoids it): `make_history` is `add_event_versions`, the printed line and 223's table say "Event Versions added".
  - Fixed: `docs/agents/redesign-tickets.md` ("Switched-off tests") and decision 1 of `redesign-plan.md` named only the `until ticket NN` form; both now name the benchmark form too.
  - Fixed: the edits during the read after an edit count in the caller, not in a `static` (`edit_one_of` gone); one `single_events` picks the single Events' Occurrences for both uses; a redundant check of `has_exceptions` dropped; `today`/`back` are `read_today`/`read_back`, `compact` is `ical_date`, `Recurring::i` is `index`; `ctrl_z` imported like the other helpers; the check's `FORM` keys are kinds (`rust`, `benchmark`, `front`).
  - Declined: building the VEVENTs with `support::event` (`core/tests/support/mod.rs`); the generator needs UTC, Berlin and all-day times, RRULEs and RECURRENCE-IDs it doesn't take. Strongest con: a second place that writes VEVENT text in the tests.
  - Declined: a type for `(core, calendar_id)` and for the week's `(NaiveDate, NaiveDate)`; one test file, three functions. Strongest con: the pair still travels together.
  - Declined: the read after an edit adds a version on each of its 21 runs; 21 among 219,630. Strongest con: the 21st run reads slightly more than the first.
  - Follow-ups: none. Conformance Breaches: none.
  - New terms (code only): `grid_read`, `Numbers`, `Recurring`, `calendar_file`, `add_event_versions`, `single_events`, `edit`, `ical_date`, the constants `IMPORTS_AGAIN`, `MUCH_EDITED_EVENTS`, `EDITS_EACH`, `EXCEPTIONS_EACH`, `RUNS`, and `BENCHMARK_NOTE`, `BENCHMARK_FILE` in `.husky/switched_off_tests.py`.
