---
name: run-part
description: "Build and review every ticket of one part of the release, one after the other in sub-agents, then /simplify and report. E.g. /run-part A."
disable-model-invocation: true
---

Run one **part** of the release document (`.scratch/freecal/release-X.Y.md` of the version under work): a row of the table in its "How it is built", as the user names it. A name that fits several rows ("B") means the first of them not finished. You are the **coordinator**: sub-agents write the code, and you start them, check their records and report. By starting the run, the user asks for these sub-agents and for the commits on the current branch.

The state is in the repository alone: tickets, commits and that table. The same command starts a run and continues one, so begin at step 1 each time.

## Steps

1. **Find where the part stands.** Read the release document's working order, "How it is built" and "Switched-off tests", and `docs/agents/building-tickets.md`. List the part's tickets in the order of the rows, leaving out those still `needs-triage`, and find each one's state:
   - **built**: `**Status:** done`, or every open box has a comment naming the later ticket that finishes it;
   - **reviewed**: built, and its last `Ticket NN: …` commit has a `Ticket NN review: …` commit after it;
   - **stopped**: a `Stop:` line in its comments without the user's answer after it. Go to "At a stop".

   Then run `git status --short`. Changes that clearly belong to the first ticket not reviewed are an interrupted step's, for its next sub-agent to be told of. Any others may be the user's: ask before going on.
2. **Ask first,** only while no ticket of the part is built. Read the part's tickets with their comments and look for what only the user can settle: a text to agree, a look, an open grilling, a choice that meets the stop test (`building-tickets.md`, "In a run"). Ask it all in one message, each question with your recommendation and its strongest con, and wait. Record each answer in its ticket's comments and commit (`Ticket NN decided: …`). With nothing to ask, go on to step 3.

   After the commit, **pause** before the first ticket, so that the user can compact: the run needs none of the tickets' text any more. Say that the answers are committed, and give this line to paste, filled in, then "go on" to continue: `/compact Coordinator of /run-part <part>. Step 2 is finished, its answers are committed in the tickets. Next: step 3, from ticket NN.` Advise against `/clear` here: with no ticket built, step 2 would start again. On "go on", compacted or not, go to step 3.
3. **Build and review,** strictly in order, one sub-agent at a time (`general-purpose`). For the first ticket not reviewed:
   1. Not built: a sub-agent told to run the `implement-ticket` skill for ticket NN, in a `/run-part` run of this part.
   2. Built: a fresh one told to run the `review-ticket` skill for it, likewise.

   Give pointers, not contents: the ticket's number, the part, and uncommitted changes that are its. After each one, check the records yourself: the commit is there, the working tree is clean, the state from step 1 has moved on, the comment has its `Builds on:` line, and after a review an outcome for each finding. A missing record goes to a fresh sub-agent to complete. A ticket left half built, for its context budget or an interruption, gets a fresh builder, which continues from the ticket comment.

   **Messages during the run** are short: the state in one line ("Ticket 188 is being built."), then the important points of the step just finished: decisions that change what the user sees or what the server holds, are costly to change later or could lose data, each with its strongest con, and serious findings of a review with their outcome. Tell each point once; repeat it only when something about it changed, or in the report. Leave out what comes next, what you will check, and what the report will hold.

   Go on to the next ticket until all are reviewed, a review wrote a `Stop:` line ("At a stop"), or the run **ends early**: a ticket isn't `ready-for-agent` or has an open blocker, an action is blocked, or a second sub-agent in a row brought the same step no further. The order is strict, so no later ticket is built then. Go to step 5.
4. **Simplify,** when every ticket is reviewed and the table's "`/simplify` done up to" is empty for the part. A fresh sub-agent runs the `simplify` skill on the commits from the part's start commit to `HEAD`, code only, in several goes where that is too much for one. Tell it to follow `CODING_STANDARDS.md` and "While building" in `building-tickets.md`; to read which code later tickets still need or delete, and leave that alone; to write the last commit it covered into the table; and to commit as `Simplify part <part>: …`, with what it changed, what it left and any decision for review in the body.
5. **Report.** Put it together from the ticket comments and commits of the whole part, not from memory, for a user who has seen none of it ("Talking to the user" in `CLAUDE.md`):
   1. where the part stands, and if it ended early, at which ticket and what it needs;
   2. the **decisions for review** still open, the costliest to change first: what was decided, the alternatives, the strongest con, and the tickets that build on it (their `Builds on:` lines);
   3. the **near misses**, each with why the run went on;
   4. the new terms, each with its place, to approve or change;
   5. the follow-up tickets, each with its Version, to promote;
   6. the Conformance Breaches added or ended, the departures from the layout plan, and the switched-off tests still off;
   7. a kind of finding that came up in more than one ticket's review: suggest `/retro` on them;
   8. per ticket, one line on what was built, with its commits;
   9. the next command: what the table's "Then" names after `/simplify`, else `/run-part` with the next part. Name what the release document puts in between, such as a try against a real server.

## At a stop

Show the user the decision: what it is about in `GLOSSARY.md` terms, what was built, the alternatives, your recommendation with its strongest con, and the later tickets that build on it with what would be rewritten. Add the ticket's other open decisions, briefly, as they can be answered now too. Then wait.

Record the answer in the ticket's comments as `<date>, the user, on decision N: …`. Where it changes the code, add a box for it and set the ticket back to `ready-for-agent` (`docs/agents/issue-tracker.md`, "Conventions", for the overview), so that step 3 builds and reviews it like any ticket. Commit (`Ticket NN decided: …`) and go on with step 3.

An answer the user gives after the report, to any open decision, is recorded in the same way.
