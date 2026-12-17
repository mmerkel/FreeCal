---
name: code-review-redesign
description: "Review one implemented redesign ticket (173 and later) with /code-review, fix the findings and commit."
disable-model-invocation: true
---

Review the one ticket the user names, from `.scratch/freecal-v1/issues/`, after `/implement-redesign` built it, and act on every finding without asking. The redesign's files are those `/implement-redesign` names: the ticket, the **layout plan** `.scratch/freecal-v1/redesign-layout.md`, `.scratch/freecal-v1/redesign-plan.md`, and `docs/agents/redesign-tickets.md`, whose rules bind every fix.

## Steps

1. **Pin the start.** The fixed point is the commit in the ticket's first `Started from commit <sha>` comment. Without one, ask the user.
2. **Review.** Run the `code-review` skill from that commit, with the ticket as the spec. Give the Spec sub-agent the layout plan's sections the ticket cites and the ticket's comments, so a recorded departure or decision reads as intended; give the Standards sub-agent `CODING_STANDARDS.md`, `docs/agents/redesign-tickets.md` and `.scratch/freecal-v1/conformance.md`, and ask it for every Conformance Breach the diff adds or ends that the ticket's `Conformance Breaches:` line doesn't name. Ask it too to search by **concept** for comments the diff made untrue: for each behaviour the diff changed, grep the words a comment would describe it with ("holds the recurrence ID", "stops FreeCal"), in files outside the diff as well, and report each comment found that the new code contradicts. For each ADR sentence the diff amends, ask it for every code path the old sentence still governs. New terms stay marked "(new term)" until the user approves them ("Talking to the user" in `CLAUDE.md`).
3. **Settle every finding** as exactly one of:
   - **fixed**: hard violations, missing or partial boxes, and code that looks wrong are always fixed;
   - **declined**: a judgement call or scope-creep finding you weighed and rejected, with the reason;
   - **for review**: a fix would change an ADR, the spec, or the ticket's outcome; leave the code, record it marked "decision, for review" with its strongest con;
   - **follow-up**: work outside the ticket; write it as a new ticket (below).

   Judgement calls and scope creep are yours to decide: fix them or decline them, naming the strongest con of the choice. Done when every finding of both axes has its outcome.
4. **Fix**, following "While building" in `docs/agents/redesign-tickets.md`, test first with /tdd where a fix changes behaviour.
5. **Follow-up tickets.** Number from the highest in `.scratch/freecal-v1/issues/` plus one, in the format of the redesign's tickets (title, **What to build**, a `Spec: …. ADRs …. Layout: …` line, Blocked by, `**Status:** needs-triage`, Effort, boxes) and a first comment `From the review of NN.` with the strongest con. A ticket that enforces an invariant picks how by "Invariants" in `CODING_STANDARDS.md`. Add a line to the plan's `## Tickets added during implementation` (create it after "Batches"): number, title, from which review, Blocked by. The user promotes it to `ready-for-agent`.
6. **Comment** on the ticket: `<date>: Review of <start>..<HEAD before fixes>.`, then one bullet per fix, decline, decision for review and follow-up, and the new terms.
7. **Finish** per "Finishing" in `docs/agents/redesign-tickets.md`, with the title `Ticket NN review: <outcome>`. In the same commit, tick the ticket's box in the layout plan's "By phase" (`- [x] **NN.**`); a follow-up ticket gets a line with an empty box there, in its phase at the place its Blocked by and "runs before/after" give, or under "Not scheduled" while it needs triage.
8. **Report**, for the user to read before the next ticket:
   - every finding with its outcome;
   - the decisions for review, this review's and the ticket's open ones from `/implement-redesign`;
   - the new terms, each with its place (glossary or code only), to approve or change;
   - the Conformance Breaches the ticket and the review added or ended, or none;
   - the follow-up tickets, to promote;
   - a finding whose kind an earlier redesign ticket's review comment already records: name both, and suggest `/retro` on them;
   - the next command. When this ticket closes a phase in `redesign-plan.md`: the phase's `/simplify` (and, after P3 and P6, `/improve-codebase-architecture`) from the phase's start commit, given the layout plan. When the next empty box in the layout plan's "By phase" is a `/simplify` within a phase: that `/simplify`, on the range its box names. Otherwise `/implement-redesign` with the first ticket in the layout plan's "By phase" whose box is empty and that is `ready-for-agent` and unblocked.
