# 274: A benchmark of the grid's read

**What to build:** A benchmark that times the window's read of a range (`Core::occurrences`, `core/src/lib.rs:828`) on a large Calendar, run today and again after 275, so that 223 decides with numbers whether the read needs an index, an R\*Tree or rereading only what a change named. Decided with the user on 2026-12-13, from the discussion of 185 (`.scratch/freecal-v1/drop-without-roots.md`): the window keeps full reads, and they are measured.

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
