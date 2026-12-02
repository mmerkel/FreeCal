---
name: implement
description: "Implement a piece of work based on a spec or set of tickets."
disable-model-invocation: true
---

Implement the work described by the user in the spec or tickets.

Read the ticket's comments first. When they leave a grilling open, hold it with /grilling before writing code. With the user away, decide each question yourself, name its strongest con, and list these decisions first in the ticket comment and the report, marked "decision, for review".

Map the code through an Explore subagent: ask for `file:line` pointers to the seams and tests the work touches, not file contents. Then read only the lines you change. Write the map, and the commit before the first layer, into a ticket comment.

Past about 100k tokens of context, commit at the next point where the checks pass, write what is left into the ticket comment, and stop.

When the work spans more than one layer (the core, the shell, the frontend), build one layer at a time. Once a layer's checks pass, commit it, report what's done and which layer is next, and stop so the user can `/compact` or start a fresh session. The review comes after the last layer, from the commit before the first.

Read `CODING_STANDARDS.md` before writing code; it is what the review checks. For every failure the code can meet, decide by its "Failures" section how it is reported, and write each choice that isn't failing the action into the ticket comment.

Use /tdd where possible, at pre-agreed seams.

Run typechecking regularly and single test files regularly. The commit's pre-commit hook runs the full suite; a failing hook means the work isn't done.

Use the vocabulary of `GLOSSARY.md`, including its "Internals" section, for names and comments. If a concept needs a term that isn't there, use one and mark it "(new term)" with a one-line definition and its place (glossary or code only) in the ticket comment. The user approves or changes it after `/code-review` lists it; "Talking to the user" in `CLAUDE.md` says what happens then.

Once done, review the work with /code-review, in a fresh session, from the commit recorded in the ticket comment.

Close the ticket: tick each box only after checking it is done. A box that is partly done, or waits on another ticket, stays open, with a comment naming what is left and which ticket finishes it. On the local tracker, set `**Status:** done` once every box is ticked, then run the `tickets-pdf` skill.

Commit your work to the current branch.
