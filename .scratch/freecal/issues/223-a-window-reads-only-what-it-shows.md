# 223: A window reads only the Entry Versions it shows

**What to build:** Reading a window's Occurrences (`shown_events_sql`, `core/src/store/sql/mod.rs`) reads every current Entry Version of the shown Calendars through the partial index on Calendar and start (178), as it read every Event Row before 178: the cost grows with the Calendars' size, not with what the window shows. Noted from the review of 178 on 2026-11-29, to take up when a real Calendar feels slow; a measurement decides between the options.

Why splitting the query into all-day and timed Events doesn't help: a search on the start can bound it only from above (it starts before the window's end), never from below, as an Event that started long ago may still run into the window. Each query would still read nearly every past Event.

Options:

- **A lower bound from the longest single Event:** search "starts after the window's start minus the Calendar's longest duration", kept per Calendar on every write. Strongest con: one very long Event makes the bound useless for its Calendar, and Recurring Events, whose end is the series', need a path of their own.
- **An R\*Tree interval index** (SQLite's extension) on start and end of the current Entry Versions, kept by triggers. Strongest con: the build must enable the module, and it is a second structure that must never drift from `entry_version`.

Added after the discussion of 2026-12-13 (ticket 185, `design/before-0.1:.scratch/freecal-v1/drop-without-roots.md`): with 272 the current version is the Event's open Version Span, so the grid reads each Event, its open Version Span and its version (`current_entry_version`); 274's benchmark measures that read, today and after 272 and 275. 275 also measures it against a copy of the current version's ID on the Event's row (`event.user_version`, rejected in the review of the design on 2026-12-13) and records both here.

Decided 2026-12-13: the window keeps reading its whole range after every change, also once it names Events by their ID (271), as a full read can't leave a stale grid. If the measurement shows the read after a write too slow, rereading only the Events a change named (their IDs in the "Occurrences changed" Signal, merged into what the window shows) is the option for writes; an index or the R\*Tree is the option for moving to another range.

- **An index on the end time** ("ends after the window's start"), an ordinary index: fast for windows around today and later, as slow as today for years back. The cheap option to measure first.
- **The R\*Tree keyed by `event_entry.id`**, its interval the current version's start and end (a Recurring Event from its series' start to its last Occurrence's end, or a far-future bound), kept by a trigger on the Version Spans; the Store Check holds its rows equal to the open Version Spans, plus `rtreecheck()`. Grid read: tree → Events of the shown Calendars → open Version Spans → versions. Float coordinates are about 2 minutes apart at today's Unix seconds: rounded outward, the exact times checked after, as today. rusqlite's `bundled` compiles `-DSQLITE_ENABLE_RTREE` (`libsqlite3-sys` 0.38.2's build script; confirm it is the version rusqlite 0.40 uses). Costs: a virtual table takes no foreign keys, CHECKs or cascades, so removing an Event or a Calendar removes its rows by trigger (strongest con); a query shape the planner must keep (a query-plan test); dearer writes (milliseconds per thousands); a never-ending Recurring Event covers all time (fine for tens).
- **Measurement decides:** on a large Calendar, today's start index, the end index and the R\*Tree, for a window around today and one years back; the R\*Tree only if the far-back window is noticeably slow with the end index.

Spec: "Local Store". Layout: "By phase", 178.

**Blocked by:** 274, 275

**Status:** needs-triage

**Effort:** M

**Version:** unassigned

- [ ] A measurement on a large Calendar shows the window's read is worth changing, and names the option chosen
- [ ] A query-plan test shows a window reads only the Entry Versions that can overlap it
- [ ] The measurement has several Calendars, few of them shown, and says whether the planner starts at `event_entry` by Calendar: since 270 `entry_version_current_start` is on `start_utc` alone, as the Calendar is on `event_entry` (decision 3 of 270, accepted 2026-12-13) (changed in 285's review: that index went in 272, and the instants are on `derived_utc_instants`, which has no Calendar either; the question is whether the planner starts there or at `event_entry` by Calendar)

## Comments

- 2026-12-13, ticket 274's benchmark (`core/tests/benchmark_grid_read.rs`, `cargo test -p freecal-core --release -- --ignored grid_read`), before 270, on the core's code of commit bb3ef04 (the benchmark as of 274's review, commit c471cb9 plus its fixes), Intel Core i7-7500U (2 cores, 4 threads, 2.70 GHz), 23 GB RAM, Linux, rustc 1.99.1, release build. Data: one Calendar of 20,000 UIDs over 5 years (2022-01-03 to 2027-01-04, so that the week 3 years back is almost 2 years in and not at the data's edge), 18,000 single Events and 2,000 Recurring Events (one in ten of the weekly and monthly ones without an end), 3,563 Exceptions; 21,563 Events with 219,630 Event Versions (10.2 each: the file imported 8 times with other titles, Ctrl+Z and redo of the last import, 200 Events edited 20 times more). Each read the median of 21 runs; two runs agreed within 2%:

  | What | Time |
  |---|---|
  | Import of the file (20,000 UIDs) | 2.2 to 2.8 s |
  | Adding the Event Versions (7 imports more, Ctrl+Z, redo, 4,000 edits) | 40.6 s |
  | Read of the week around today (2026-09-28 to 2026-10-05, 703 Occurrences) | 69.2 ms |
  | Read of a week 3 years back (2023-09-25 to 2023-10-02, 634 Occurrences) | 53.9 ms |
  | Read of the week around today right after an edit in it | 69.3 ms |

  The two weeks have about as many Occurrences, so the gap between them is what reading further back costs, not fewer Occurrences. 275 runs it again, and once against a throwaway `event.user_version`. (Rewritten in the review of 274: the first numbers, on data starting 2023-09-04, read a week 3 years back that was 3 weeks into the data, with 141 Occurrences.)
- 2026-12-18, ticket 275's runs of 274's benchmark (same command, data and machine as above: Intel Core i7-7500U, 2 cores, 4 threads, 2.70 GHz, 23 GB RAM, Linux, rustc 1.99.1, release build), on 275's code (the commit "Ticket 275: …" on top of 3fe95a0): once on the Version Spans as committed, twice, and once on a throwaway change that wasn't committed, option C of ADR 0023's Considered Options ("A copy of the user's mark on the Event's row"): a column `event_entry.user_version`, set by a trigger on each insert of an open Version Span and emptied by one on its end, `event_entry_never_changes` narrowed to the other columns, and `current_entry_version` read as `event_entry JOIN entry_version ON entry_version.id = event_entry.user_version` (no foreign key on the copy). Each read the median of 21 runs; same data (21,563 Events, 219,630 Entry Versions):

  | What | Before 270 (above) | Version Spans (two runs) | `event_entry.user_version` |
  |---|---|---|---|
  | Import of the file (20,000 UIDs) | 2.2 to 2.8 s | 3.72 s, 3.68 s | 3.88 s |
  | Adding the Entry Versions (7 imports more, Ctrl+Z, redo, 4,000 edits) | 40.6 s | 162.6 s, 164.8 s | 134.9 s |
  | Read of the week around today (703 Occurrences) | 69.2 ms | 48.9 ms, 49.2 ms | 46.7 ms |
  | Read of a week 3 years back (634 Occurrences) | 53.9 ms | 35.9 ms, 36.0 ms | 33.7 ms |
  | Read of the week around today right after an edit in it | 69.3 ms | 49.1 ms, 48.9 ms | 46.6 ms |

  Verdict: the copy makes the read after an edit about 5% faster (49.0 to 46.6 ms), not more than 20%, and that read takes 49 ms without it, under 50 ms, so neither condition of 275 holds: the Version Spans alone stay. Seen beside it, for this ticket: adding the Entry Versions takes four times as long as before 270 (the writes, not the read; the copy's run took 17% less), and the import half as long again; no ticket measured where between 270 and 275 that came.
- 2026-12-18, after 275's review: where the fourfold time of adding the Entry Versions came from. Timed step by step (same command, data and machine): each of the 7 imports 5.0 s, the Ctrl+Z of the last 50.3 s, its redo 77.1 s, the 4,000 edits 2.2 s. A write reads the current Entry Version of each Event it changes (`current_version_of`, `store/sql/mod.rs`, from `history/mod.rs`), filtering `current_entry_version` by Event Entry; 272 rebuilt that view on the Version Spans but kept its `event_entry` from `entry_version`, so SQLite scanned every open Version Span per Event instead of searching `entry_version_span_open`: a Ctrl+Z or redo of an import grew with the square of its Events. Unseen until 275, as 272 switched Undo off (before 272, ticket 284's code, the quarter-size Ctrl+Z took 1.8 s; at 275, 3.7 s). Fixed by the view taking `event_entry` from the open Version Span, with a query-plan test (`a_write_finds_an_events_current_version_through_the_index`). Rerun with the fix:

  | What | Before 270 | 275 | 275 with the fix |
  |---|---|---|---|
  | Import of the file (20,000 UIDs) | 2.2 to 2.8 s | 3.72 s | 3.64 s |
  | Adding the Entry Versions | 40.6 s | 162.6 s | 47.1 s (Ctrl+Z 5.0 s, redo 5.0 s) |
  | Read of the week around today | 69.2 ms | 48.9 ms | 50.3 ms |
  | Read of a week 3 years back | 53.9 ms | 35.9 ms | 36.8 ms |
  | Read of the week around today right after an edit in it | 69.3 ms | 49.1 ms | 49.9 ms |

  The reads don't use the changed column's lookup; their 1 to 3% is taken as noise between runs. Left unexplained: each import about 25% slower than before 270 (quarter size 1.25 s against 1.0 s) and the first import 3.6 s against 2.2 to 2.8 s, likely the Version Span written and ended per Event and the one-current-Exception trigger; not measured.
- 2026-12-19 (from the discussion after 273): ticket 285 moves the Derived UTC instants to `derived_utc_instants`, one narrow row per current Event Entry. An index on the end time would then go on that table and cover only current Events. Its benchmark (in-memory, 10,000 current Events) measured the range query at 0.55 ms against 4.7 ms with the instants on `entry_version`, as SQLite filters on the narrow rows first; measure the options here on top of it.
- 2026-12-19, ticket 285's runs of 274's benchmark (same command and machine): before 285 (6dca105) 59.3 / 38.4 / 56.9 ms; with `derived_utc_instants`, two runs, 50.4 / 39.4 / 68.9 ms and 52.0 / 38.1 / 74.0 ms (the week around today, 3 years back, around today after an edit; adding the Entry Versions 49.6 s against 51.5 s). The narrow rows don't speed the read: the range condition (`shown_events_sql`) reads `all_day` from `entry_version`, so SQLite reads every current Entry Version before filtering, whichever table leads the plan. The read after an edit looks 20 to 30% slower, unexplained. An index on the end time on `derived_utc_instants` needs the condition to read only that table, for example with `all_day` (or the range's bound for each kind) beside the instants.
- 2026-12-19 (with the user, going over 285's decisions): the direction is to copy `all_day` into `derived_utc_instants`, so that the range condition reads only that table, stays exact, and an index there can serve it. `all_day` is needed because an all-day Event's instants are 00:00 UTC of its dates and are compared with the window's dates (`StoredRange::from_day_seconds`, `event/times.rs`), while a timed Event's are compared with the window's instants (its Display Time Zone midnights). The copy is written in the same insert as the instants (`versions::open`), from the same fields; recomputing under other time zone rules doesn't change it, and ending the span deletes the row. Strongest con: a copy of a content field in derived data. Built in 285's review, where the Store Check holds it equal to the Entry Version's (see 285's comments). Rejected:
  - Storing all-day instants at Display Time Zone midnights: against ADR 0007, which rejected floating times because their instants change with the Display Time Zone; a change of the Display Time Zone would rewrite every all-day row.
  - A coarse filter in SQL (`start_utc < max(?2, ?4) AND end_utc >= min(?1, ?3)`) with `StoredRange::overlaps` exact in Rust: the overlap rule in two places, guarded only by a test that the SQL is never stricter.
  - Separate date and instant columns for all-day and timed Events: the same copy of `all_day`, encoded by which pair is filled, plus nullable pairs every reader of the start (ordering, `RangeEvent::start_utc`) must handle.
  - Two queries joined by `UNION`, one per kind: both still read `all_day` from `entry_version`.
- 2026-12-19, after 285's review (`all_day` copied into `derived_utc_instants`, the range condition reading only that table, no index yet): 49.3 / 34.4 / 49.3 ms and 51.3 / 37.3 / 52.7 ms (same three reads, same machine); adding the Entry Versions 52.9 s and 52.6 s. The indexes on the table are this ticket's to measure.
- 2026-12-19, where the grid read's time goes (274's benchmark, release build, same machine, with a temporary timer around `Store::shown_events_in` in `event::occurrences`, not committed; medians of 21 runs or more): the range query alone takes 10.7 / 10.3 ms before 285 (6dca105) and 8.4 / 8.2 ms after 285's review (72e72c9), the week around today and 3 years back, returning 554 and 447 Events, while the whole read takes 51.9 / 38.1 ms and 50.1 / 37.1 ms. So:
  - The range query is about a sixth of the read. About 42 ms come after it: for each Event found, the Unsent Changes of its UID and the Events of the UID are read (a query each, once per UID), and Recurring Events are expanded into Occurrences. Which of these costs most isn't measured.
  - The narrow table made the query about 20% faster, not tenfold: the query before 285 already read only the current Entry Versions (from the open Version Spans through `entry_version_span_open`, then each Entry Version by its ID), not the past ones (176,504 Entry Versions for 21,563 Events), so both read the ~21,500 current rows; the gain is the narrower rows. The 554 Events found read their whole Entry Version in both.
  - An index here can save at most the query's ~8 ms, leaving the read at about 42 ms. Making the grid read noticeably faster needs a measurement of those 42 ms first. 285's in-memory measurement (0.55 ms against 4.7 ms) was of the SQL alone and didn't predict this read.
- 2027-01-01, from the review of 189, which left it open: the grid builds each shown Recurring Event's rule twice per range read, once as `shown_events_in` (`core/src/store/sql/mod.rs`) reads it, again as `Loaded::of_uid` reads the UID only to list its Exceptions (`occurrences`, `core/src/event/mod.rs`). Let the grid get a UID's Exceptions through `Loaded` without building the rule again. Not measured.
