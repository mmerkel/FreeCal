---
name: implement-ticket
description: "Implement one ticket of .scratch/freecal/issues/ in one session. Use only when the user asks for this skill by name or a /run-part run hands you a ticket to build."
---

Implement the one ticket you were named, from `.scratch/freecal/issues/`. `docs/agents/building-tickets.md` holds the rules for building and finishing, and names the **release document** and the **layout plan**. Handed the ticket by `/run-part`, follow its section "In a run" too.

## Steps

1. **Orient** (about 20k tokens). Read the ticket with its comments, `docs/agents/building-tickets.md`, `CODING_STANDARDS.md`, the ADRs and spec sections the ticket cites, and in the release document "Texts", the ticket's row, "How it is built" and "Switched-off tests". Where the release document and the spec or an ADR differ, the release document holds. If the ticket has a `Layout:` line, read the sections it cites and every layout-plan line naming its number. A ticket that isn't `ready-for-agent` or has an open blocker: tell the user and stop. When a comment leaves a grilling open, hold it with /grilling; with the user away, decide each question yourself, name its strongest con, and list it first in the ticket comment and the report, marked "decision, for review". Done when you can name the files you will change and the seam each box is tested at.
2. **Locate** the code by the symbols the ticket and the layout plan name, with `grep -n` or LSP, and read only the lines you change. Where a name has gone stale, find the code and correct the name there.
3. **Record the start.** Write `Started from commit <sha>.`, the commit before your first change, into a ticket comment; a ticket whose last such comment has no review after it keeps that one, as you continue its build. If the ticket is the first of a part in the release document's "How it is built", and its table has no start commit for the part yet, write that commit there too.
4. **Build**, one layer as the ticket says, test first with /tdd at the seams the ticket or the layout plan names, following "While building" in `docs/agents/building-tickets.md`. Run typechecking and single test files as you go.
5. **Finish** per "Finishing" in `docs/agents/building-tickets.md`, with the title `Ticket NN: <outcome>`.
6. **Report**: what was built, the switched-off tests turned off and on, the departures from the layout plan, the new terms, the decisions for review, the Conformance Breaches added or ended (or none), and the next command: `/review-ticket NN` in a fresh session.
