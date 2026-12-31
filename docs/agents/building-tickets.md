# Building and finishing a ticket

Rules shared by `/implement-ticket`, `/review-ticket` and `/run-part`, for every change made under a ticket. Two files bind a ticket beside its own text:

- the **release document** of its `**Version:**`, `.scratch/freecal/release-X.Y.md`: what the version includes, the working order, "How it is built" and "Switched-off tests";
- the **layout plan**, `.scratch/freecal/redesign-layout.md`, only for a ticket whose `Layout:` line cites it: target modules, types, tables and test seams. It holds the sync tickets of 0.1. A ticket of a later version cites the former one, of the merging design: `git show design/before-0.1:.scratch/freecal-v1/redesign-layout.md`, to be checked against the code and the ADRs, and never amended.

## While building

- **Switched-off tests.** Switch off exactly the tests the ticket's boxes name, as `#[ignore = "until ticket NN: <why>"]` in Rust or, in the frontend, the comment `// until ticket NN: <why>` on the line right before `.skip`, in the form the pre-commit check (`.husky/switched_off_tests.py`) accepts, NN the ticket that turns each back on. A benchmark, a test run only when asked, is instead `#[ignore = "benchmark: <why>"]`, only in a file `core/tests/benchmark_*.rs`. Turn on or rewrite the tests that name this ticket (`grep -rn "until ticket <this>"`). A test of a feature that goes for good is deleted with the feature. Every other test stays green. Code exists for the target design only: a step whose sole purpose is keeping an old test passing is a switched-off test instead.
- **Departures** (a ticket that cites the layout plan). Where the code takes a different module, type, table or seam than the layout plan, the layout plan is amended: edit its section to the new shape and add `(changed in ticket NN: <why>)`. Later tickets read the plan, not your diff.
- **Names.** Use `GLOSSARY.md`'s vocabulary, its "Internals" too, and the layout plan's names where the ticket cites it. A concept with neither gets a name marked "(new term)" with a one-line definition and its place (glossary or code only) in the ticket comment; the user approves it later ("Talking to the user" in `CLAUDE.md`). Until then `GLOSSARY.md` gets only what a ticket's box asks for.
- **Rules from changed decisions.** When the user turns a decision into a rule ("nothing lost silently") or replaces one, or the diff amends an ADR sentence, grep for every place the old or the new rule applies (readers, writer, Undo, and checks that test the value) and list them in the ticket comment, each with how it now follows the rule.
- **Context budget.** Past about 100k tokens of context, commit at the next green point, write what is left into the ticket comment, and stop.

## Finishing

Done when each line holds:

1. **Switched-off tests:** `grep -rn "until ticket <this>"` finds nothing the ticket should have turned on, each test switched off in this session names the ticket that turns it back on, and the release document's "Switched-off tests" table matches.
2. **Layout plan,** where the ticket cites it: every module, type, table or seam the session's diff changed matches its section, or the section carries the `(changed in ticket NN: …)` note.
3. **Boxes:** each ticked box was checked as done, ticked boxes the session's diff touched included (untick one the change undid). A box partly done or waiting on another ticket stays open with a comment naming what is left and which ticket finishes it. Boxes for `GLOSSARY.md` or `CODING_STANDARDS.md` entries are done in this ticket. `**Status:** done` once every box is ticked. Then `docs/agents/issue-tracker.md`, "Conventions", for the overview and the release document's list.
4. **Conformance Breaches:** the ticket comment has a line `Conformance Breaches:` naming each one the diff adds or ends (`CODING_STANDARDS.md`, "Conformance"), or `none`, and `.scratch/freecal/conformance.md` follows: a breach added gets a line, one ended is struck with the ticket's number. Look for them where the diff stores a field, reads one back, or writes iCalendar or another Provider's format.
5. **Comments:** for each function, type, column or table the diff renamed, moved or changed in what it does, `grep -rnE "//.*<name>"` over `core/` and `src-tauri/`, and `grep -rn` over `src/` where the window uses it, finds no comment the new code makes untrue. Search by name only, comment lines only; the review's Standards sub-agent searches by concept.
6. **Commit** to the current branch once the pre-commit hook passes; a failing hook means the work isn't done. The title says which step it is:
   - `Ticket NN written: <title>` for a ticket file committed on its own;
   - `Ticket NN: <outcome>` for the implementation;
   - `Ticket NN review: <outcome>` for the review's fixes, follow-up tickets included;
   - `Ticket NN decided: <outcome>` for the user's answers recorded in a ticket on their own;
   - `Simplify part <part>: <outcome>` for the `/simplify` after a part.

   The body says what changed in `GLOSSARY.md` terms, and repeats the `Conformance Breaches:` line.

## In a run

`/run-part` has the tickets of one part built and reviewed by sub-agents, one after the other, on the current branch. For the sub-agent handed a ticket, these hold on top of the skill's steps:

- **The caller is the run, not the user.** Nobody answers a question: decide it yourself and record it, numbered, as "decision, for review" with its alternatives and strongest con. Where the skill says to tell or ask the user and stop, stop and return that to the run.
- **The ticket is the record.** A later session continues from the tickets and commits alone, so everything the report needs is in the ticket's comments and committed. Uncommitted changes the run names as this ticket's are an interrupted step's: read them, then finish or redo them.
- **Open decisions of earlier tickets.** Read the decisions still for review in the part's earlier tickets. Follow them, and write a line `Builds on:` into the ticket comment naming each one this ticket's code depends on (`329, decision 2`), or `none`.
- **A blocked tool call** (permission or auto mode) that the ticket can't be finished without: return it to the run as what is blocked and why.
- **The stop test,** by the reviewer, after the fixes, on each decision of the ticket still for review. The run stops for a decision only if all three hold:
  1. it is open: the user might well choose an alternative, and no ADR, spec section, release document or ticket settles it;
  2. later tickets of the part build on it: several, or one whose code mostly depends on it;
  3. changing it after them means rewriting a lot of code: another table structure, another core interface, another way of working. Names, texts, layout and what is confined to a few places never count.

  In doubt the run goes on: the user accepts some rework. Write one line per decision into the review comment: `Stop: decision N, <the tickets that build on it, and what would be rewritten>`; or, where 1 and 2 hold and 3 doesn't, `Near miss: decision N, <the tickets, and why the run goes on>`.
- **Return** at most 15 lines: done or not, the commits, what is left or blocked, and any `Stop:` line. The rest of the skill's report is in the ticket comment already; the next command is the run's to choose.
