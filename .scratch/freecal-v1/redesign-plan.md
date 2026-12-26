# Redesign plan: tickets from 173 on

The plan for rewriting the tickets that implement ADRs 0017 to 0020 (Calendar History, Unimplemented Fields, sync from the server's marks, Undo as a Snapshot, Conflicts) and for implementing them. Each batch below runs in a fresh context window of at most 130k tokens; start one with "run batch Bn of `.scratch/freecal-v1/redesign-plan.md`". A batch ends by committing, ticking its line under "Batches" and writing anything the next batch needs into this file, never only into the conversation.

Start of the redesign: tag `design/snapshot-line` (commit `065a8e8`). Diffs and reviews of the redesign as a whole start there.

## Decisions (2026-11-28, agreed with the user)

1. **Switched-off tests, not glue code.** A ticket doesn't write code that a later ticket deletes only to keep an old test passing. A test whose feature is being replaced is switched off on purpose: `#[ignore = "until ticket NN: <why>"]` in Rust; in the frontend, the comment `// until ticket NN: <why>` on the line right before `.skip` (changed in ticket 173: switching the test back on leaves its name as it was). A benchmark, a test run only when asked and no ticket switches on, is `#[ignore = "benchmark: <why>"]`, only in a file `core/tests/benchmark_*.rs` (changed in ticket 274, accepted by the user 2026-12-13). Ticket NN switches it back on or rewrites it, and has a box for that. A test of something that goes for good (the Change Journal, Propagate, Unsent Changes) is deleted in the ticket that removes the feature. Every other test stays green, so "the checks pass" still means a ticket is done.
   - A test stays switched off for at most 3 to 4 tickets. During that window, the new code that replaces the feature is covered by tests at its own seam.
   - A check in the pre-commit hook makes sure every switched-off test names a ticket that isn't done (first ticket, 173).
   - The app may lack a feature between tickets (e.g. no undo between the new Entry Versions and the new Undo): no real Local Store exists.
2. **Ticket size by tokens.** A ticket fits in one context window: about 20k for orientation, about 80k for the work, room left for the hook's output. In practice one layer (core, shell or frontend) and a diff of roughly 300 to 600 lines. The Effort line stays (S or M); the token budget is the binding limit.
3. **Short tickets.** A new ticket states the outcome, the boxes and the switched-off tests it turns on or off, and cites ADRs, spec sections and the layout plan instead of repeating them. No grilling history. Decisions that aren't in the ADRs or the spec go into the ticket text, not into comments.
4. **Numbering from 173.** The old tickets 133 and later are deleted (git keeps them), except 139, 140, 141 and 170 (ready-for-human, unrelated), which stay as they are. In scope as well: the Google tickets 163 and 164, and older tickets that build on the redesign (15, 21, 22 and whatever else B1 finds); these are rewritten as new tickets too, or only have their references fixed if their content still holds.
5. **A new skill, `implement-redesign`**, a variant of `.claude/skills/implement/SKILL.md`: reads the layout plan instead of mapping the code with an Explore subagent; knows the rules for switched-off tests; one ticket is one session in one layer, so no stopping between layers; records each departure from the layout plan in that plan, with the ticket's number. `/code-review` still follows every ticket, in a fresh session (the main safety net while tests are switched off), through `/code-review-redesign`, which fixes the findings, decides the judgement calls itself, files work outside the ticket as `needs-triage` tickets and commits (changed 2026-11-28, agreed with the user). The rules both skills share are in `docs/agents/redesign-tickets.md`.
6. **Sequential, on the current branch.** No `implement-spec` and no parallel worktrees: the tickets touch the same files.
7. **`/simplify`** at the end of every phase, on the phase's diff, given the layout plan so that it keeps structure that was chosen on purpose. **`/improve-codebase-architecture`** twice: after the sync phase (before the Conflict and window tickets build on it), and at the end. Not before (the layout plan does that job) and not in between (glue and switched-off tests would mislead it).
   - **A phase that grows is cut** (2026-11-30, agreed with the user): P2 grew from inserted tickets to about P1's diff before its own tickets were half done, so it gets `/simplify` at two further points, marked in `redesign-layout.md`'s "By phase": before 179 (on 178, the ADR 0021 tickets and the parsed-once chain) and after 182 (on 179 to 182, once the Change Journal is gone). Each run covers the diff since the previous one (recorded under the phases table) and is told which code goes and in which ticket (`journal/` and Unsent Changes in 182 and 192, 178's carried ID column in 182, `sync/caldav/resource/` in 187), so that it doesn't polish code about to be deleted. The same applies to a later phase whose diff outgrows one review.
   - **Two more cuts in P2** (2026-12-08): P2 grew again, from ADR 0022's tickets. A third `/simplify` runs now, before 222, on `a91ecfd..` (236, 237, 255 to 257: about 3,700 lines added and 1,800 removed outside `.scratch/` and `docs/`), because 222, 221, 258 to 262 and 252 build on the types those tickets reshaped (`EventSchedule`, `RecurrenceId`, `ExcludedDates`), as 236 and 237 were run before 187 so that it is written against the stricter types. A fourth runs after 252, before 183, on the scope tickets (222, 221, 258 to 262, 252), so that the window's history tickets and 186, 187 start from them reviewed; the end-of-phase run then covers 183 to 218 and 263. Each is told what goes next: `shifted_or_moved` (260), `moved_start` (259), `now_at` (261, if nothing reads it), `Opened::load_row` (221), `sync/caldav/resource/` and `caldav_server_object`'s text (187), the reader's `calendar_level` (242). Strongest con, accepted: 259 to 262 rewrite parts of `event/scope.rs` and `event/rule.rs` that the third run reads, so it leaves their structure alone and changes them only where a finding outlives those tickets.
   - **Two more cuts in P2** (2026-12-13): 183 and 184 with their reviews added about 3,600 lines and removed 340 outside `.scratch/` and `docs/` since the fourth run (about 1,300 of them tests, 400 generated), and the end-of-phase run would also have covered the Version Span tickets and 185 to 218. A fifth `/simplify` runs now, before 274, on `74cc0c3..3e1ec98` (183, 184), told what goes next: the reads of `begin` and `end` (`Store::key_versions` and the Undo line's reads in `store/sql/mod.rs`, `taken_back` in `history/undo.rs`) in 272 and 275, an Undo's copy of an Entry Version in 273, the window's naming of Events by Combined Event Key and 221's refresh of keys in 271, `sync/caldav/resource/` and `caldav_server_object`'s text in 187, the reader's `calendar_level` in 242. A sixth runs after 271, before 185, on the Version Span tickets (274, 270, 272, 275, 273, 285, 271), because 185, 186 and 187 build on the `event_entry` table and the Version Spans, as the third run came before 222. The end-of-phase run then covers 185 to 218 and 263 to 266, cut once more after 187 if its diff outgrows one review (decided when 187 is done). Strongest con, accepted: 272, 275 and 273 rewrite part of what the fifth run reads, so a finding there only if it outlives them; one session more than a single run after 271, which would have been about twice any earlier run and left the Version Span tickets built on 183's and 184's core code unreviewed.
   - **Three more cuts in P2** (2026-12-25, asked by the user in batch D7 of `.scratch/freecal-v1/undo-and-conflicts-decisions.md`): the Undo and Divergence tickets add about fifteen tickets before the rest of P2, so `/simplify` runs after 310 (on 292 to 296, 300, 302 and the merge, before the Divergence call builds on it), after 314 (on the Divergence call and the Undo, before the window builds on it) and after 318 (on the window tickets, before 276 and 185); the end-of-phase run covers 276 to 218. Each run's line in `redesign-layout.md`'s "By phase" names the code that goes later. The pending run "after 291" becomes the one after 318, as its tickets 292 to 296 move into the run after 310.
8. **A layout plan for the backend** (`.scratch/freecal-v1/redesign-layout.md`): modules and files, main types and tables, the seams where `/tdd` tests sit, and which tests through the core interface (`core/src/lib.rs`) survive the whole redesign. Central interfaces (the store of Entry Versions, the comparison of the two sides, the Incoming Sync) designed with `/codebase-design`'s "design it twice". A target that tickets may amend, not a contract. New names are proposed as new terms for the user to approve (CLAUDE.md).

## Phases (draft; the ticket plan below settles them and lists its changes)

| Phase | Content (old numbers) | After the phase |
|---|---|---|
| P0 | Check for switched-off tests in the pre-commit hook | — |
| P1 | Identity by Combined Event Key (142); Unimplemented Fields tree, CalDAV reader and writer (143, 144); the comparison of the two sides as a pure function (167) | `/simplify` |
| P2 | Calendar History: Entry Versions, Snapshots, Undo, dropping (145 to 148); the Change Journal goes | `/simplify` (also before 179, after 182, before 222, after 252, before 274, after 271, after 310, after 314 and after 318, decision 7) |
| P3 | Sync from the server's marks (149 to 155, 157, 169, 171); Propagate and Unsent Changes go | `/simplify`, `/improve-codebase-architecture` |
| P4 | Conflicts in the core (133 to 135, 168, 166, 21) | `/simplify` |
| P5 | Window (158 to 162, 136, 137, 156, 172, 15, 22) | `/simplify` |
| P6 | Google (163, 164, and older Google tickets that build on these) | `/simplify`, `/improve-codebase-architecture` |

Record the commit at the start of each phase here when implementation begins, for the phase's `/simplify` and review.

- P0: started at `366db47` (ticket 173).
- P1: started at `219b694` (ticket 174).
- P2: started at `00c4529` (ticket 178).
- P2, first `/simplify`: on `00c4529..3a4f052` (178 to 235). The next one starts at `3a4f052`.
- P2, second `/simplify`: on `3a4f052..a91ecfd` (179 to 241). The next one starts at `a91ecfd`.
- P2, third `/simplify`: on `2c8fc00..b7ee055` (236 to 257). The next one starts at `b7ee055`.
- P2, fourth `/simplify`: on `b06860d..74cc0c3` (222, 221, 258 to 262, 267, 252, 268). The next one starts at `74cc0c3`.
- P2, fifth `/simplify`: on `74cc0c3..e403081` (183, 184 and their reviews). The sixth starts at `e403081`; record its end here, where the end-of-phase one starts.
- P2, sixth `/simplify`: on `f46b341..42b5fe6` (the Version Span tickets). The seventh, after 310, starts at `42b5fe6`.

## Batches

- [x] **B1, the ticket plan.** Read `GLOSSARY.md`, ADRs 0017 to 0020, the spec's sections they touch, `CODING_STANDARDS.md`, and the old tickets 133 and later (skim; their "What to build" and boxes, not their comments). Find older tickets that name any of them in `Blocked by` or text (`grep -l`). Sort the existing tests (Rust and frontend) into survive / rewrite / delete-with-their-feature, at the level of files or test modules, via an Explore subagent asked for a list, not contents. Write into this file, under "Ticket plan": every new ticket (number from 173, title, a few sentences of scope, layer, phase, Blocked by, the old tickets it replaces), the table of switched-off tests (test, off in ticket, on in ticket; check the 3 to 4 ticket limit), and the test sorting. Each old ticket in scope maps to new tickets or to "dropped, because …". Don't write ticket files yet.
- [x] **B2, the layout plan and the skill.** Map the backend through an Explore subagent (seams, modules, tables, `file:line` pointers, no contents). Write `.scratch/freecal-v1/redesign-layout.md` as in decision 8, ordered by phase, naming which new ticket creates or changes each module. Propose new terms to the user. Adjust the ticket plan where the layout shows a ticket too large or in the wrong order. Write `.claude/skills/implement-redesign/SKILL.md` per decision 5 (use `/writing-for-agents`).
- [x] **B3 and later, the ticket files.** Write about 8 to 10 tickets per batch (173 to 214) from the ticket plan and the layout plan, using the terms of `redesign-layout.md`'s "New terms" (approved 2026-11-28), in the format of `docs/agents/issue-tracker.md` and decision 3, each citing the sections of `redesign-layout.md` it builds. Note here which numbers each batch wrote.
  - [x] B3 wrote 173 to 182 (2026-11-28).
  - [x] B4 wrote 183 to 192 (2026-11-28).
  - [x] B5 wrote 193 to 202 (2026-11-28).
  - [x] B6 wrote 203 to 214 (2026-11-28).
  - **Conventions B3 set, for the later batches:** a ticket that takes over an old one cites it as `` `git show design/snapshot-line:.scratch/freecal-v1/issues/NNN-….md` `` (the old files are deleted in the last batch) and still states the outcome in a few bullets, so it reads without the old file. Order: title, **What to build** with bullets, one line `Spec: …. ADRs …. Layout: "<section>", …`, then Blocked by, Status, Effort, then **Switched-off tests** / **Deleted tests** where the plan's tables name some (with the exact `until ticket NN: <why>` note), then the boxes. A box "`GLOSSARY.md` follows" where the plan's glossary table lists the ticket. Never write the bold Status label in a ticket's body: the hook's ticket check reads the first one.
  - **Choices B3 made that later tickets rely on:** 178 keeps old 145's carried ID column (glue named in the ticket; 182 deletes it, as this plan's table says). Until 182 every write, 180's Undo included, goes through the `JournalTransaction`, which calls the `SnapshotWriter`, so Unsent Changes are still recorded and an Undo reaches the server. 180 refuses an Undo whole where it would leave out an Event (Conflict, read-only or removed Calendar); 181 replaces the refusal by the report. 181 rewrites `guests.rs`' switched-off test to ADR 0020's rule (Events with guests are undone like any). No ticket before 186 tests the Unimplemented Fields through an Undo (the Entry Versions don't carry them yet). 177 is M (old 167 was S, plus old 21's rules). `tickets-pdf` wasn't run per writing batch while old and new ticket files overlapped; the last batch of writing ran it. That hold ended with the writing batches: implementing and reviewing a ticket runs `tickets-pdf` per `docs/agents/redesign-tickets.md`, "Finishing" 3.
  - **Choices B4 made that later tickets rely on:** 183 also adds to the core the number of Events an Undo changes per Calendar (old 158's core box; too small to reopen 180), so it is "window (+ the counts)". An Event's History line "replaced by the server's version" moves from 184 to 190, as it needs the Conflict. 185 drops at start and once a day (not at the start of each write), and writes roots and edges as one entry each for 188 and 190. 189 runs the First Sync, until 194, through the same plan and writer with an empty `Base`; it treats what `compare_event` could combine as a Conflict until 198. 190 is M (old 133 was S; it gains the window's sync display, the History line and old 21's Conflict Event Entries). 190 adds the open-Conflict count to "Sync status changed"; 202 builds on it. 191's restore of a changed Event asks first (181), no longer a refusal. **For B5 and B6:** old 152's test "the Mass-Change Guard doesn't count a Server Event Replacement" belongs in 201; old 133's "untrusted base leaves the Last Agreed Version empty" test in 195; old 134's "restore by 'Undo this Event' in the Calendar History resolves the Conflict" in 207.
  - **Choices B5 made that later tickets rely on:** 193's server's form in place is one function of `history/` that 213 reuses for Google's answer. 194 ends 179's one Snapshot per First Sync page and 189's separate First Sync path; the window's "Loading…"/"Not loaded yet" texts come back in 202. 195 makes the untrusted base a case of the plan that is always a Server Event Replacement; 198's merge branch leaves that case alone (its test sits in 198). 198 adds the core's report of each Incoming Sync's Server Event Merges in the Signal and the Event's History line "on the server, before combining" (184 came first); 179 already has the zero-length trigger. **For B6:** 206's toast reads 198's Signal; 207 adds the Calendar History's line "combined with a change on the server" (old 168), the last of 159/160/168; 205 wires the Conflict mark's click, which 202 leaves doing nothing; 203 writes the words and actions for 200's "writes refused" (bar, "Stop waiting" with 200's count, the error when removing the mark fails) and 201's paused Sync Error ("Send", the unsent reason "paused"); 200 and 201 leave the window a plain fallback text for their new Sync Error kinds. 200 drops old 166's "Stop waiting ends a Conflict" test: ADR 0019 doesn't say so, and 191's rules end Conflicts.
  - **Choices B6 made, for the last batch and the implementers:** Blocked by differs from the table above in 205 (adds 202, whose Conflict mark it wires) and 207 (adds 191 and 198: "Undo this Event" on a Conflict is the restore, and it names merged Events); the table is updated. 204 adds a field to the Occurrence the core interface returns, whether its Event is in Conflict, read from 190's `conflict` table (no new storage; 190 sends "Occurrences changed" but leaves the Occurrence type as it is), so it is "window (+ the Occurrence's flag)". 203 writes the bar component that 206's Conflict bar reuses. 206's merge toast has no "Show" until 207 adds it. 210 writes no migration for neutral names (no real Local Store; old 163 asked for one). The glossary box for Google Server Object sits in 212, which creates `google_server_object`, not 210. 212 marks every Google Calendar read-only and refuses removing the mark until 213, which applies 200's rule. 214 refuses a re-login as another Google account (new, not in old 26). The last batch deletes old 22, 25, 26 and 172 too, as 201/203, 212, 213/214 and 209 replace them.
- [x] **Last batch, the switch.** Delete the old ticket files 133 and later (except 139, 140, 141, 170) and the old tickets that new ones replace. Fix references to old ticket numbers in the remaining tickets, the spec, the ADRs, `GLOSSARY.md` and `TODO.md` (`grep -rn -E 'ticket[s]? (1[3-7][0-9])'` and the `Blocked by` lines). Run `tickets-pdf`. Commit.
  - **What the switch did (2026-11-28):** deleted old 133 to 138, 142 to 169, 171, 172, 21, 22, 25 and 26. Renumbered the bodies and `Blocked by` lines of the open tickets 09, 11, 12, 15, 18, 23, 24, 27, 68, 71, 73, 74, 75, 126, 140, 170 and freecal-v2's 01 and 02, plus ADRs 0013, 0015, 0019, `TODO.md`, `docs/research/caldav-duplicate-uids.md` and four code comments; 20's "Split into" now names 190, 191, 199, 204, 205. Dated comments, done and wontfix tickets, the critiques and ADR history lines keep the old numbers (the table "Old tickets in scope" maps them); open tickets whose comments cite them got a comment saying so. Choices: 11 drops old 138's rule (the sides are compared at the next Incoming Sync) and is blocked by 182 for old 147; 24's one-sided Undo of a move cites 181; 71 is blocked by 181 (old 148 there meant the Undo); 27 is blocked by 211 (the login).

## Tickets added during implementation

From 2026-12-25 the tickets of the Undo and Divergence decisions are planned in `.scratch/freecal-v1/undo-and-conflicts-decisions.md`, "Writing the docs"; its batch D7 adds them here.

Tickets that reviews found outside their ticket, with the review that found them. `/code-review-redesign` writes them as `needs-triage`; the user promotes them. This list keeps where each came from; its order, run constraints and changes are in `redesign-layout.md`, its status in the ticket and `tickets.pdf`.

- 215, every recurrence ID is readable: from the review of 174.
- 216, the Store Check reads every Entry Version; the writer reads its own text back: from the conformance discussion of 2026-11-28 (`conformance.md`).
- 217, an Exception created on both sides is compared with its Occurrence: from the build of 177 (with the user).
- 218, an edited description drops its HTML: from the review of 177.
- 219, excluded dates are a set: from the grilling on `/simplify` over 174 to 177 (2026-11-28).
- 220, the rules per property name in one table: from the same grilling.
- 221, the window refreshes every Combined Event Key it holds: from the same grilling.
- 222, writes name Events by Combined Event Key: from the review of 178 (with the user, 2026-11-29).
- 223, a window reads only the Entry Versions it shows: from the review of 178.
- 224 to 228, ADR 0021 ("No failure is silent") for the existing code: from writing the ADR (with the user, 2026-11-29). 224 the shell and panics, 225 the iCalendar code, 226 the rest of the core, 227 the window, through a core command that logs for it (decided with the user), 228 a repeating failure logged once.
- 229, a Local Store Malfunction stops FreeCal: from the grilling after the review of 225 (with the user, 2026-11-29), amending ADR 0021.
- 230, rescue from a Local Store Malfunction: from the same grilling.
- 231 and 232, an Event's stored times, then its rule, parsed once, when read: from the discussion of 229's decision 1 (with the user, 2026-11-29), run before 179 so the tickets from 179 on build on parsed values and 216's Store Check reads every Entry Version through the reader.
- 233, a Known Server Resource is held by its path: from the review of 226, kept apart from 187, as 187 is already M.
- 234, an Event's times are named Event Times or Shown Times in code: from the review of 231; run before 232 (decided with the user, 2026-11-29).
- 235, a floating Event is read in the zone it was pinned to: from the review of 232's decision 4 (with the user, 2026-11-30; rewritten the same day from rewriting the UNTIL alone).
- 236, an Event's rule is always built at its Event Times, and 237, Excluded Dates and the rule's steps take a Normal Form with its start: from the grilling on the first P2 `/simplify` (with the user, 2026-11-30), run after 182 and before 187 so the tickets that follow are written against the stricter types.
- 238, the writer takes only what the Local Store holds, and reads it back exactly: from the discussion of 216's decisions (with the user, 2026-12-01), run after 216 and before 186, whose Store Check of the tree enforces its new Property Rules column.
- 239, a second `CALSCALE` is left out and the Store Check compares the derived instants: from the review of 216 (fused with the former 240, with the user, 2026-12-01); run after 238 and before 180 (decided with the user, 2026-12-01).
- 241, every stored value is read through `stored`, which Clippy enforces: from the review of 180 (with the user, 2026-12-01). Blocked by 182; numbered 241 as 239 names the former 240.
- 242, the calendar level of a text isn't kept in the Unimplemented Fields: from a discussion with the user (2026-12-02), amending ADR 0017. Run before 186, which then needs no rule for leaving calendar-level entries out.
- 243, `account`, `calendar` and `app_state` are `STRICT`, and 244 and 245, every read, then every write, goes through the Local Store Connection: from the discussion of 241 (with the user, 2026-12-02). 244 runs after 196, so that reads 192 deletes or 196 moves aren't rewritten first.
- 246, a side of the comparison without its Recurring Event is compared against another side's, and without any a time with a zone counts by its instant: from the discussion of 237's decision 2 (with the user, 2026-12-02). Run before 189, the comparison's next caller.
- 252, an Occurrence in the skipped hour is found by a recurrence ID in another zone, 253, Excluded Dates and Exceptions move with their Occurrences, and 254, stored Excluded Dates are of their start's kind: from the review of 237. 252 and 253 are blocked by 257, which replaces 254.
- 255, an imported Recurring Event replaces everything with its UID, 256, a recurrence ID has one stored form, compared as text, and 257, excluded dates are wall times in the Event Schedule: from the grilling on how recurrence IDs are stored and compared (with the user, 2026-12-03, ADR 0022). Run in this order before 222. 256 replaces 246.
- 258, the scope question asks whether changed events whose Occurrence goes are removed or kept: from the same discussion (with the user, 2026-12-03). Blocked by 257.
- 259, a change of a Recurring Event's timing keeps Exceptions and Excluded Dates by their original start, and 260, "Also change …" names the fields it changes, is ticked at first, and carries no time: from the discussion of 252 and 253 (with the user, 2026-12-05). 259 replaces 253 (wontfix); 252 is triaged and runs after 257. Order: 258, 259, 260.
- 261, saving an edit closes the editor without opening the details again: from the same discussion (with the user, 2026-12-05). Runs before 259, which then needs no step to find where the changed Occurrence went.
- 262, "all events" makes the series what the changed Occurrence is: from the same discussion (with the user, 2026-12-05). Runs after 260.
- 263, Exceptions beside an Event that doesn't repeat are stored as the server has them: from the grilling on broken server shapes (with the user, 2026-12-06 to 2026-12-08, ADR 0022). No repair at read and no Pending Repair; Exceptions naming no Occurrence belong to their Recurring Event until a change of timing (258 to 260 changed). Blocked by 258 and 187.
- 270, Events and Version Spans: from the discussion of 185 (with the user, 2026-12-13, `.scratch/freecal-v1/drop-without-roots.md`), which also changed 185, 188, 190, 198, 205, 206 and 223: every Snapshot goes after 90 days, without roots or Sync-only Snapshots, and an open Conflict expires (Conflict Expiry). Runs after 182 and before 185.
- 271, The window names Events by their ID: from the same discussion; an Exception keeps its `event_entry` row when its recurrence ID changes form (270), so the window can hold the Event's ID.
- 272, 273 and 274: 270 split on 2026-12-13 so each ticket fits one session (about 150k tokens): 270 the Event's own row, 272 the Version Spans, 273 the Undo's same Entry Version; 274 the benchmark the user asked for, run before 270 and after 272.
- 275, the readers read Version Spans: 272 split on 2026-12-13 after the review of the design, so that each part fits one session and the tests stay green between them: 272 replaces `begin` and `end` with the Version Spans for the writers and the readers of the present, switching off the tests of Undo, redo and An Event's History (decision 1); 275 moves those readers of the past and switches their tests on. The same review made the user's mark the open Version Span, with no `user_version` column (275 measures that against the column), added the composite keys of the server's mark and the Last Agreed Version (188, 190), the re-forming test (270) and the benchmark's history (274); ADR 0023 supersedes ADR 0018.
- 279 to 282, and 277 rewritten: from the discussion of 277 (with the user, 2026-12-15): the recurrence ID goes back to the Entry Version, the Event Entry's ID identifies an Exception, and the user's creation never looks back (ADRs 0019, 0020, 0022, 0023). 279 and 280 rename first, so that the documents already use the new names; 281 comes before 277, as an Undo can't go through a creation that always makes a new Exception; 282 comes between 188 and 189. 277 no longer waits for 247. If 277 outgrows its session, the removal of `Loaded::in_form` and of the Exceptions-last order is split off.
- 284, an Undo is tested between every two states of a UID, and an import takes a UID's Exceptions without their series together and counts every Exception it loses: from the retro on 277, the test agreed with the user on 2026-12-16. Blocked by 277, runs before 272.
- 283, the scope question says at most how many cancelled events come back: from the review of 278, settled with the user on 2026-12-15. Blocked by none.
- 285, only a current Event has derived UTC instants: from the discussion after 273 (with the user, 2026-12-19). The instants move from every Entry Version to `derived_utc_instants`, one row per open Version Span, so no row of the past holds derived data and an Undo's bring-back needs no step of its own; the `derived_` prefix names tables of computed data. Blocked by 273, runs before the sixth P2 `/simplify`; 223's index on the end time would go on the new table.
- 290, the Snapshot Writer changes an Event by its ID: from decision 6 of 287 (with the user, 2026-12-19). `SnapshotWriter::replace` and `delete` take the `EventEntryId`, so after loading the core names an Event only by its ID; the Incoming Sync's pairing carries the stored Event's ID. Blocked by 287, blocks nothing, core only; before or after 271, before the `/simplify` after 271, so the sync tickets start from the ID.
- 303 to 306, a read names its Snapshot: from the grilling after 302 (with the user, 2026-12-22). The Snapshot a read was made at replaces the Occurrence Version (303) and the Event Fingerprint (304), and gives a base for comparing a whole Recurring Event (305) and the scoped changes (306) rather than refusing them. 303 blocks 291; 305 and 306 block nothing in the window.
- 268, a Recurring Event's rule is walked once per step, not once per Exception or Excluded Date: from the review of 252. Blocked by none; approved by the user on 2026-12-11, runs after 252.
- 269, a scope edit walks each rule once, for every question it asks: from the fourth P2 `/simplify`. Wontfix (with the user, 2026-12-11): at the walk's limit a step takes about 50 ms in a release build.
- 292 to 296, the Occurrence Identity, the details read by it, the Occurrence Reference checked by every edit, delete and count, and the Event Fingerprint for the wider scopes; 291 rewritten as the window's part; 297 (Exceptions that name no Occurrence) and 298 (a Conflict has a kind) from the grilling of 291 (with the user, 2026-12-21); 297 done 2026-12-22 (ADR 0022 stays, nothing built); 298 done 2026-12-22 (no Conflict kind: a Stale Edit is combined by Field Group or asked about in the editor), giving 300 (winning by Field Group, core), 302 (a Stale Edit combined or asked about, core), 291 rewritten again (the editor) and 301 (the grid, split from 291), in that order after 296, and amending 205. 294 stays open until 186: its last box, a change to Unimplemented Fields only refusing each change, needs Entry Versions that hold them (2026-12-22).
- 319, An Event's History shows the Field Group Comparison's rows: from the review of 302 (with the user, 2026-12-25). Blocked by 186, 311, 316; runs after 186, which comes after 316 in P2.
- 305 wontfix and 307 to 318, the Undo and Divergence decisions (with the user, 2026-12-24 and 2026-12-25, `.scratch/freecal-v1/undo-and-conflicts-decisions.md`; ADR 0024): every Divergence is merged Field Group by Field Group and written at once where nothing clashes, a Clash answered in the Field Group Comparison, never one side winning whole. 315 (no Recurring Event opened whole, replacing 305), 307 to 309 (the one merge: single Events, Recurring Events, one Event on both sides; 217 wontfix, taken into 308), 310 (a Log line for a new invalid Exception), 311 (the Divergence call, replacing `OnConflict`), 312 to 314 (Ctrl+Z and redo by `undoes`, an Undo as a Divergence, Restore Version and Revert Change), 316 (the Field Group Comparison), 317 (Undo and redo in the window), 318 (the import asks first). 303, 304 and 306 changed; 291 and 301 rewritten on the Field Group Comparison; 185, 190, 191, 193, 195, 198 to 201, 204 to 207, 11, 24, 71 and 126 rewritten (batches D6 and D7). Run in that order after 302, then P2 from 276; two `/simplify` runs more (decision 7).
- 320, the Event Comparison List: split from 316 in batch D7 (2026-12-25), as one ticket for both components was L. Blocked by 316, runs after it; 291, 317 and 318 wait for it.
- 321, No Recurring Event is read whole: from the review of 315. Blocked by 315; ready-for-agent (2026-12-26), runs after 315, before 307.
- 322, An Occurrence is followed in one place, and a change acts on what it found: from the review of 321, rewritten with the user (ADR 0025). Blocked by 321; needs-triage.
- 323, The window holds only Occurrence References: with the user after the review of 321 (ADR 0025). Blocked by 322; needs-triage.

## Ticket plan

Written by B1 (2026-11-28). B2 may adjust sizes and order where the layout shows a need; record each change here.

### Changes to the draft phases

- **Conflicts move into P3.** The comparison ticket (189) ends the old Conflict detection, so the Conflict tests switched off there have to come back within 3 to 4 tickets: recording and resolving Conflicts (190, 191) follow it directly. P4 keeps the Server Event Merge, what each side changed, writes refused and the Mass-Change Guard.
- **An Event's History moves into P2** (184), right after the Change Journal goes, for the same reason. The Calendar History window stays in P5: the Change Journal dialog's tests are deleted with the dialog (182), and 207 writes new ones (see the table).
- **Old ticket 21 is split**, not rewritten: its rule per Occurrence for Recurring Events belongs in the comparison (177), its whole-UID Conflict in 190 and 191, and "what each side changed" per Occurrence in 199.
- **Old 147 is split** into the core's Undo (180, and asking first in 181), the removal of the Change Journal (182) and, as before, the window (183).
- **B2's changes** (from the layout plan, `redesign-layout.md`): old 180 split into 180 (the Undo of a whole Snapshot, Ctrl+Z and redo) and 181 (asking first, limits to one UID, moves), as the Undo and its test rewrites don't fit one context window; the server undo tests come back in 181, not with the Change Journal's removal, which shrinks 182. Tickets from the old 181 on are renumbered by one (now up to 214). `begin` and `end` move from 179 into 178, so 178 writes no placeholder for `end`. Old 147 now maps to 180, 181 and 182.
- **Layers.** Where a ticket changes the core interface's types, the window has to follow in the same ticket, because the generated types bind them (174, 182, 187, 190, 194). These tickets keep the window's part to what the type change forces.

### New tickets

B1's tickets. Those added during implementation are listed under "Tickets added during implementation", not here.

| # | Title | Scope | Layer | Phase | Blocked by | Replaces |
|---|---|---|---|---|---|---|
| 173 | Switched-off tests name an open ticket | A pre-commit check: every `#[ignore = "until ticket NN: …"]` and every `it.skip` carries such a note, and ticket NN exists and isn't done. Bare `#[ignore]` and `it.skip` are refused. | tooling | P0 | none | — (decision 1) |
| 174 | An Event is identified by its Combined Event Key | 142 as written: the core interface and the window name Events by key; `EventEntryId` leaves the generated types; the row ID stays inside the core. | core + window | P1 | none | 142 |
| 175 | Unimplemented Fields: the tree, its canonical form and the CalDAV reader | 143 as written. Pure code. | core | P1 | none | 143 |
| 176 | The CalDAV writer builds a resource from managed fields and the tree | 144 as written. Pure code. Takes over the ideas of the patching writer's tests worth keeping (hostile Event Rows, folding and CRLF, VTIMEZONE), as `resource/tests.rs` is deleted in 187. | core | P1 | 175 | 144 |
| 177 | The comparison of the two sides, as one function | 167, plus old 21's rule per Occurrence: a change to a Recurring Event counts for every Occurrence, an Exception's for its own; the Field Groups from one exhaustive function; a winning side for "… all over the later changes". Pure, unit-tested. | core | P1 | 175 | 167, part of 21 |
| 178 | Event Versions are rows that never change; `event` becomes a view | 145 as written, with a bare `snapshot` table (ID and time) so that `begin` and `end` refer to Snapshots from the first row (B2). The Change Journal keeps recording. | core | P2 | 174 | 145 |
| 179 | The Snapshot's origin, the line's triggers and the Store Check | 146: every write makes one Snapshot with its origin (an action of the user records which), each First Sync page an Incoming Sync Snapshot as any write is (no special case). Adds the core's part of removing a Calendar (ADR 0023, "Removing a Calendar"): its Entry Versions go, Snapshots left empty go. | core | P2 | 178 | 146, core part of 172 |
| 180 | Undo and redo are Snapshots in the core | First part of 147: an Undo of a whole Snapshot through 177's comparison, made at once where every Event can be taken back and refused with the toast where it would change nothing; the next Ctrl+Z's Snapshot (in effect, passing over Incoming Sync Snapshots and Undos) and the next redo's Undo. New core functions and interface types beside the Change Journal's undo, which stays until 182; the window doesn't call them yet. Rewrites the undo tests of `recurrence_scopes.rs`, `recurring_events.rs`, `import_run.rs` and the reusable whole-Snapshot scenarios of `undo_per_event.rs`. | core | P2 | 177, 179 | 147 (part) |
| 181 | An Undo asks first about what it leaves out | Second part of 147: an Undo limited to one UID; Events left out with their reason (Conflict, read-only, removed Calendar) and nothing written until answered; moves with one side unwritable; "Undo the others" and "… all over the later changes" (177's winning side); Ctrl+Z passing over Snapshots of which nothing can be written. The core interface reports what was left out; the window only shows it in plain words (183). Rewrites the server undo tests switched off in 180. | core | P2 | 180 | 147 (part) |
| 182 | The Change Journal goes | Last part of 147: its tables, the hash and its migrations, undo per Event, the listings, the Dangerous Undo and the carried ID column, from the core, the interface and the window (the Change Journal's dialog, which today's code calls "Undo History", though the glossary's Undo History is now what Ctrl+Z steps through; and the History button). Keeps `mass_change_guard::exceeded` for 201. `GLOSSARY.md` and `CODING_STANDARDS.md` follow. | core + window | P2 | 181 | 147 (part) |
| 183 | Ctrl+Z and redo in the window: the toasts and the dialog asking first | 158 as written, on the interface of 180 and 181. | window (+ the counts, B4) | P2 | 182 | 158 |
| 184 | An Event's History in its details | 160 without its three lines that need later tickets: "changed in fields FreeCal doesn't show" moves to 186, "since before <date>" to 185, "replaced by the server's version" to 190 (B4). | core + window | P2 | 182 | 160 |
| 274 | A benchmark of the grid's read | New (2026-12-13): times `Core::occurrences` on a large imported Calendar, today and after 275, with a history behind the data and the read after an edit, for 223. | core | P2 | — | — |
| 270 | The Event's own row | New (2026-12-13, from the discussion of 185; split the same day): one `event_entry` row per Event, which Entry Versions refer to; an Exception keeps its row when its recurrence ID changes form. | core | P2 | 182, 274 | — |
| 279 | Event Entry and Entry Version in the code | New (2026-12-15): `event` → `event_entry`, `event_version` → `entry_version`, their types and comments; nothing else changes. | core | P2 | 270 | — |
| 280 | An entry of the Unimplemented Fields is an Unimplemented Field | New (2026-12-15): the type `Entry` and what is named after it. | core | P2 | 279 | — |
| 281 | An Undo names the Event Entry by its ID | New (2026-12-15): an operation of the Snapshot Writer that makes content current for a given Event Entry, in place of `create`. | core | P2 | 279 | — |
| 277 | The recurrence ID belongs to the Entry Version | New (2026-12-13), rewritten 2026-12-15: the column moves, a trigger holds one current Exception per Occurrence, a creation always makes a new Exception. | core | P2 | 279, 281 | — |
| 272 | Version Spans in place of `begin` and `end` | Split from 270 (2026-12-13), split again the same day: Version Spans and `incoming_entry_version` in the schema, every writer, the readers of the present and the Store Check; the user's mark is the open Version Span. Tests of Undo, redo and An Event's History switched off until 275. | core | P2 | 270 | — |
| 275 | Undo, redo and An Event's History read Version Spans | Split from 272 (2026-12-13, review of the design): the readers of the past; 272's switched-off tests on again; 274's benchmark again, also against a throwaway `event.user_version`. | core | P2 | 272 | — |
| 273 | An Undo brings back the same Entry Version | Split from 270 (2026-12-13): a new Version Span on the same row, no copy. | core | P2 | 275 | — |
| 271 | The window names Events by their ID | New (2026-12-13): the core interface and the window name Events by `event_entry.id`, which stays through re-forming, instead of by Combined Event Key; 221's refresh of keys goes; full reads stay. | core, window | P2 | 270 | — |
| 185 | Snapshots dropped after 90 days | 148 on 270's, 272's and 275's tables: every Snapshot older than 90 days goes, then what nothing refers to; later tickets add their reference to the drop's list (188, 190). An Undo whose taken-back Snapshot is dropped can't be undone. An Event's History reads "since before <date>". (Changed 2026-12-13: no roots or edges.) | core | P2 | 182, 275 | 148 |
| 186 | Entry Versions carry Unimplemented Fields | 149 as written; an Event's History reads "changed in fields FreeCal doesn't show"; turns on 294's switched-off test and closes 294. | core | P2 | 175, 184 | 149 |
| 187 | The Sender builds every resource from Entry Versions; the Mirror's text goes | 150 as written; the window loses the view of the server's original text. | core + window | P2 | 176, 186 | 150 |
| 188 | The server's Current-Version Mark | 151 on 270's `event_entry` row: `server_version`, a reference the drop keeps (changed 2026-12-13: no root, no trigger refusing the delete). | core | P3 | 185, 187 | 151 |
| 282 | An Incoming Sync finds an Exception's Event Entry | New (2026-12-15): ADR 0019's four steps, pure, for 189's plan. | core | P3 | 188, 277 | — |
| 189 | The comparison against the server's marks; Incoming Sync Snapshots and Server Event Replacements; Propagate goes | 152 as written, through 177. Every Event changed differently on both sides is replaced for now (the Server Event Merge is 198). Ends the old Conflict detection. | core | P3 | 177, 188, 282 | 152 |
| 190 | The core records and reports Conflicts | 133 as written, with old 21's whole-UID Conflict (a Conflict Event Entry per single Event of the UID) and old 15's last box (overall status Conflict); the window's sync display follows the new Sync Status. Conflict Expiry after 90 days (added 2026-12-13). | core + window | P3 | 189 | 133, last box of 15, part of 21 |
| 191 | The user resolves a Conflict | 134 as written, the restore of a whole Recurring Event's UID included. | core | P3 | 190 | 134, part of 21 |
| 192 | An Outgoing Sync sends what differs between the Current-Version Marks; `unsent_change` goes | 153 as written. | core | P3 | 189 | 153 |
| 193 | One sync activity per Calendar; read-back; the server's form of a write is an Incoming Sync change | 154 as written, but the server's form is an Incoming Sync Snapshot, not put in the sent one's place (2026-12-08). | core | P3 | 192 | 154 |
| 194 | A server Calendar is stored empty when added; its First Sync is a Full Fetch | 155 as written; the window drops the First Sync flag. | core + window | P3 | 193 | 155 |
| 195 | Mark Reconciliation and the untrusted base | 171 as written. | core | P3 | 190, 194 | 171 |
| 196 | Write Permissions and Guards go | 157 as written. | core | P3 | 193, 194 | 157 |
| 197 | The round-trip check at fetch | 169 as written. | core (+ a note in the details) | P3 | 186, 187 | 169 |
| 198 | The Server Event Merge | 168's core part; its toast moves to 206. | core | P4 | 190 | 168 (core) |
| 199 | A Conflict shows what each side changed | 135, with old 21's Occurrences named per side for a Recurring Event. | core | P4 | 190 | 135, part of 21 |
| 200 | Writes refused: changes wait as when offline | 166's core part: the Sync Error "writes refused", privileges read on every Poll, the mark only by the user or when added, setting the mark drops the Unsent Changes as a Snapshot of its own origin and ends the open Conflicts, removing the mark asks the server. | core | P4 | 180, 192 | 166 (core) |
| 201 | The Mass-Change Guard checks every Outgoing Sync | 22's core part, including the call "Send". | core | P4 | 192 | 22 (core) |
| 202 | Status Marks, the Unsent Mark and the progress of a long sync | 161 as written. | window (+ the Signal) | P5 | 192, 194 | 161 |
| 203 | The window's actions on Sync Errors | "Send" on a paused Calendar (22), the bar for "writes refused" with "Stop waiting and mark read-only" and removing the read-only mark (166). | window | P5 | 200, 201, 202 | 22 (window), 166 (window) |
| 204 | The Conflict badge on Event chips | 136 as written. | window (+ the Occurrence's flag, B6) | P5 | 190 | 136 |
| 205 | The Conflict list in the window | 137 as written; the Editor Notice of an Event in Conflict, "Compare" on 291's Notice and "Restore my version" in the Event's History added by 298. | window | P5 | 191, 199, 202, 204 (202 added by B6), 291 (added by 298) | 137 |
| 206 | The Conflict bar and the toasts | 162, plus 168's toast after a Server Event Merge. | window | P5 | 198, 205 | 162, 168 (toast) |
| 207 | The Calendar History window | 159 as written, with new tests in place of the deleted Change Journal dialog's. | core + window | P5 | 183, 185, 191, 198 (191, 198 added by B6) | 159 |
| 208 | The dialog that chooses server Calendars to add | 156 as written. | window | P5 | 194 | 156 |
| 209 | Removing a Calendar says it can't be undone | 172 as written; the core's part is in 179, 190, 192. | window (+ counts) | P5 | 11, 179, 192 | 172 |
| 210 | Google's reader and the neutral names | 163 as written. | core | P6 | 176, 186 | 163 |
| 211 | A Google Account: browser login, Available Calendars, removal | 164 as written. | core + shell + window | P6 | none | 164 |
| 212 | Add a Google Account's Calendars and pull them, read-only | 25, reworded to the marks (it still names a pointer and a Join). | core | P6 | 194, 208, 210, 211 | 25 |
| 213 | Write to Google Calendars | 26's boxes on writing: conditional writes from the Entry Versions, Google's answer as the server's form, Undo, Conflicts, Mass-Change Guard and offline against the fake Google server, an Exception without its Recurring Event. | core | P6 | 193, 201, 212 | 26 (part) |
| 214 | Google login expiry; exports keep Google's fields | 26's other boxes: an expired login is a Sync Error asking to log in again; `google:` entries exported as `X-` properties and read back on import. | core + window | P6 | 09, 213 | 26 (part) |

The order of implementation is in `redesign-layout.md`, "By phase", which lists each phase's tickets in that order.

### Old tickets in scope

| Old | Goes to |
|---|---|
| 133, 134, 135, 136, 137 | 190, 191, 199, 204, 205 |
| 138 | dropped: wontfix already; the User's Pointer is gone (ADR 0018) |
| 142, 143, 144, 145 | 174, 175, 176, 178 |
| 146 | 179 |
| 147 | 180, 181, 182 |
| 148, 149, 150, 151, 152, 153, 154, 155, 156, 157 | 185, 186, 187, 188, 189, 192, 193, 194, 208, 196 |
| 158, 159, 160, 161, 162 | 183, 207, 184, 202, 206 |
| 163, 164 | 210, 211 |
| 165 | dropped: wontfix already; Held during Undo is gone (ADR 0020) |
| 166 | 200, 203 |
| 167 | 177 |
| 168 | 198, 206 |
| 169, 171, 172 | 197, 195, 209 (core part in 179) |
| 139, 140, 141, 170 | stay as they are |
| 15 | stays; only its last box is open, which 190 ticks; references fixed |
| 18 | stays; references fixed (Blocked by 190, 192, 201) |
| 20 | stays wontfix |
| 21 | dropped, because it is split into 177, 190, 191 and 199 |
| 22 | 201, 203 |
| 23 | stays; references fixed (Blocked by 16, 190) and "a Conflict stops from syncing" reworded to "the server's version replaces changes" |
| 25 | 212 |
| 26 | 213, 214 (it was L) |
| 09, 11, 12, 24, 68, 71, 73, 74, 75, 126 | stay; references fixed (143 → 175, 144 → 176, 147 → 180 to 182, 148 → 185, 149 → 186, 153 → 192, 161 → 202, 163 → 210, …); 71 cites ADR 0018's former section "The pointers" |

### Switched-off tests

Spans count tickets from off to on; all are within 3. Tests not listed are either untouched, rewritten in the ticket that changes their feature, or deleted with it (see "Test sorting").

| Test | Off in | On in | Why |
|---|---|---|---|
| `core/tests/undo_per_event.rs`, `an_event_changed_since_has_its_later_changes_undone_first::{an_added_event_moved_to_another_calendar, an_updated_event_edited, an_updated_event_deleted, through_several_later_changes_newest_first, past_an_undo_to_the_change_that_leads_back}`, `a_split_by_this_and_following::{is_undone_whole_after_a_change_of_either_half, goes_with_an_earlier_change_it_followed}` | 179 | 180 | the Change Journal's undo of an Event changed since writes it twice in one Snapshot, which 179's zero-length trigger refuses; 180 rewrites the scenarios worth keeping on the Undo of a Snapshot and deletes the rest (added in ticket 179, agreed with the user 2026-11-30) |
| `core/tests/caldav_sync.rs`, the undo of a sync (`restores_*`, `of_a_journal_transaction_*`, `of_a_delete_*`, `brings_back_*`, `of_one_event_of_a_sync_*`, `undoing_the_sync_that_brought_*`) | 180 | 181 | undo becomes a Snapshot; 181 rewrites them with the Undo that asks first |
| `core/tests/caldav_send.rs`, `undoing_*` and `an_undone_sync_*` | 180 | 181 | same |
| `core/tests/caldav_first_sync.rs`, the two `comes_back_with_the_undo…` tests | 180 | 181 | same |
| `core/tests/guests.rs`, `undoing_a_sync_skips_an_event_with_guests` | 180 | 181 | same |
| `src/lib/UndoDialog.test.ts`, the non-dangerous tests (deleted in 182 with the dialog: they pass a Dangerous Undo, a removed type) | 182 | 183 | the interface's undo types change; 183 rewrites the toasts and dialog |
| `src/lib/windowDialogs.test.ts`, the Undo flow outside the describe "the Undo History" (the Change Journal's dialog; in 182 those calling the removed `undo` were deleted, "offers no Undo" switched off) | 182 | 183 | same |
| `src/App.events.test.ts`, the undo toast and Ctrl+Z tests (deleted in 182, as they call the removed `undo`/`undoHistory`; the delete test keeps its toast without Undo) | 182 | 183 | same |
| `src/App.import.test.ts`, "Undo undoes its Journal Transaction" (in 182 cut to the import's toast, as its Undo called the removed `undo`), "offers no Undo" | 182 | 183 | same |
| the core's tests of `event_history` (deleted in 182 with `change_journal_list.rs`, as they call the removed `Core::event_history`; 184 writes them anew) and `App.events.test.ts`'s "has its History" tests | 182 | 184 | An Event's History is read from the Calendar History |
| `core/tests/caldav_send.rs`, the ETag and Conflict group (`an_edit_is_not_written_over_a_newer_*`, `an_update…`/`a_delete_without_a_stored_etag_waits`, `a_write_answered_without_an_etag_*`) | 189 | 192 (the last one 193) | the old Conflict detection goes; 192 sends from the marks, 193 reads back |
| `core/tests/undo.rs` and `core/tests/event_history.rs`, every test | 272 | 275 | Undo, redo and An Event's History read `begin` and `end`, which leave `entry_version` for the Version Spans |
| the tests elsewhere that make an Undo or redo: `core/tests/` `caldav_calendars.rs` (2), `caldav_first_sync.rs` (2), `caldav_send.rs` (8), `caldav_sync.rs` (9), `entry_versions.rs` (`an_undo_*`, `a_move_its_undo_*`), `guests.rs` (1), `import_run.rs` (3), `recurrence_scopes.rs` (18), `recurring_events.rs` (2), `snapshots.rs` (1); `core/src/store/sql/` the readers of the past in `every_reader_of_the_past_*` | 272 | 275 | same |

Deleted, not switched off, though their feature comes back: the Change Journal's listing (`core/tests/change_journal_list.rs`, `src/App.journal.test.ts`, `windowDialogs.test.ts` "the Undo History") goes in 182, and the Calendar History window (207) is 25 tickets later; 207 writes its tests anew from US-83 and US-155, using those files' scenarios (git keeps them).

### Test sorting

From an Explore subagent's sort by names and keywords, not test bodies; B2 confirms where it reads the code.

**Survive** (at most the rename of `EventEntryId` to the key in 174, and helpers updated): `core/tests/` `caldav_accounts`, `caldav_discovery`, `caldav_calendars` (check `removing_an_account_removes_…_their_history` in 179), `clock`, `settings`, `sidebar_state`, `view_state`, `local_account`, `local_store`, `local_calendars`, `event_times`, `import`, `events`, `sync_timing`, most of `sync_status`, the Ignored Resource and pairing group of `caldav_sync` (harness changes where they assert the Mirror, in 187), the scheduling and UID hand-on group of `caldav_send`; unit tests in `sync/caldav/mod.rs`, `caldav.rs`, `import/`, `structured_text.rs`, `guests.rs`, `event/times.rs`, `event/recurrence_id.rs`, `sync_scheduler.rs`, `mass_change_guard.rs` (kept for 201); every test in `src-tauri/`; frontend `App.test`, `App.navigation`, `App.settings`, `App.sidebar`, `fakeCore.test`, `tauriCore.test` and `i18n` (keys updated), `Toast`, `shortcuts`, `skippedEvents`, `Sidebar.accounts`, `syncDisplay` (its Conflict state in 190), and the `src/lib` tests of `browserContextMenu`, `colourScheme`, `EventEditor`, `gridDrag`, `palette`, `repeat`, `ScopeDialog`, `Sidebar`, `week`, `shownTimes`, `windowModel`; the Scope Prompt, one-dialog, writes and import groups of `windowDialogs.test.ts`. Helpers survive: `core/tests/support/` (`yoga()` returns a key from 174), `src/test/*` (`answers.ts` and `ids.ts` follow the interface).

**Rewrite**, in the ticket named:
- the undo tests of `recurrence_scopes.rs`, `recurring_events.rs`, `import_run.rs` (the "no Journal Transaction" ones become "no Snapshot") and the reusable scenarios of `undo_per_event.rs`: 180;
- the server undo tests listed above: 181; `UndoDialog`, the undo parts of `windowDialogs`, `App.events`, `App.import`: 183; `event_history`: 184;
- `caldav_send.rs` "send results" (the patching writer's assertions, unknown fields kept): 187;
- `caldav_sync.rs` "pull" group (`a_sync_pulls_*`, `a_sync_deletes_*`, `a_sync_replaces_*`, `a_sync_token_*`, floating zones): 189;
- `offline_editing.rs`, `sync/caldav/sender.rs` tests on resource naming and refusals: 192;
- `caldav_first_sync.rs`, `sync_status.rs`'s First Sync tests: 194;
- `read_only.rs` (without the Guards' exceptions): 196;
- `caldav_sync.rs` read-only and permission group, `caldav_send.rs` `a_write_the_server_refuses_is_a_sync_error_of_the_calendar`, `caldav.rs` `a_write_refused_for_its_content_is_no_refusal_of_writes`: 200 (the privilege read once at adding survives);
- `CalendarGrid.test.ts` "an Occurrence with Unsent Changes", `unsent.test.ts`, the unsent count in `App.sync.test.ts`: 202; `App.quit.test.ts` survives as long as the interface reads as before (192's box), else 202.

**Delete**, in the ticket that removes the feature:
- 182: `core/tests/change_journal.rs`, `change_journal_list.rs`, the Dangerous Undo and per-Event mechanics of `undo_per_event.rs`, `journal/mod.rs` tests, the Dangerous Undo tests in `caldav_sync.rs`, `App.journal.test.ts`, `UndoDialog`'s and `windowDialogs`'s dangerous parts;
- 187: `sync/caldav/resource/tests.rs` (ideas carried to 176), `store/schema.rs` `an_href_is_never_both_mirrored_and_ignored` (or rewritten for the Ignored Resources);
- 192: the Unsent Changes and Sent Event Rows group of `caldav_send.rs`, the stored send-failure tests of `sender.rs`;
- 194: `caldav_sync.rs` `a_calendar_whose_first_sync_didnt_finish_*`, `sync_status.rs` `a_calendar_quit_during_its_first_sync_*`, the three "First Sync is unfinished" tests of `App.sync.test.ts`, `unsent.test.ts` "an unfinished First Sync holds the changes back";
- 196: `store/mod.rs` `only_its_guard_makes_a_write_permission`.

### Answers from B2

- **Unsent Changes between 182 and 192**: little code, so the order stays; 182 moves it into the Snapshot Writer and 192 deletes it with the table. Details: `redesign-layout.md`, P2, 182.
- **180 and 182's size**: 180 split (see "B2's changes"). 182 is mostly deletions once the server undo tests move to 181.
- **177 and the Entry Version's type**: 177 compares a value type of its own, the Entry Version Content, which 178's row stores; no order change.
- **Old Conflict tests**: none exist (no Conflict code yet); the ETag group of `caldav_send.rs` in the table is all that 189 switches off.

### Consistency with `GLOSSARY.md` (checked 2026-11-28)

The plan's decisions agree with the glossary's entries; the plan uses no term that is neither there nor in ADRs 0017 to 0020 ("switched-off test" is this plan's process word, not a domain term). Two points to know:

- **The First Sync between 179 and 194.** The glossary (and ADR 0018) has a First Sync take in everything as one Incoming Sync Snapshot. From 179 until 194 replaces the old First Sync, each page it writes is an Incoming Sync Snapshot of its own, as every write makes a Snapshot. That is the old First Sync recorded honestly, not glue; 179's text says so, and no test asserts one Snapshot per First Sync before 194.
- **"Undo History"** names a dialog in today's code (the Change Journal's) but, in the glossary, what Ctrl+Z steps through. 182 removes the dialog; 183's toasts and 207's window must not take the name back for a dialog.

Entries marked "until the code follows ADR …" are revised by the ticket that makes the change; each such ticket gets a box "`GLOSSARY.md` follows" for these:

| Ticket | Entries |
|---|---|
| 178 | Event Row (`event` is a view), Entry Version (no longer the Change Journal's), Server Object and Corresponding Server Object (Entry Versions), Recurrence ID as obtained |
| 182 | Change Journal, Journal Transaction, Journal Event Modification, Record a Journal Event Modification, Transaction Origin (a Snapshot's origin), Dangerous Undo go; Database Transaction and Incoming Sync lose the Journal Transaction; First Sync's "the Change Journal doesn't record it" |
| 186 | Entry Version (Unimplemented Fields stored) |
| 187 | Mirror goes; CalDAV Server Object (no text), Known Server Resources, Ignored Resource ("kept in the CalDAV table"), Database Transaction (the Mirror's writes), Sync Engine ("the only code that writes the Mirror") |
| 189 | Propagate a Server Object goes |
| 192 | Unsent Change (derived, no list), Sent Event Rows goes, Sender, Outgoing Sync ("changes the Mirror"), Combined Event Key ("what an Unsent Change is about") |
| 196 | Write Permission, Guard, Unguarded Write go |
| 212 | Google Server Object (no JSON) (moved from 210 by B6: 212 creates the table) |
