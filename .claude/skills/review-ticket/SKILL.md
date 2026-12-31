---
name: review-ticket
description: "Review one implemented ticket of .scratch/freecal/issues/ with /code-review, fix the findings and commit. Use only when the user asks for this skill by name or a /run-part run hands you a ticket to review."
---

Review the one ticket you were named, from `.scratch/freecal/issues/`, after `/implement-ticket` built it, and act on every finding without asking. `docs/agents/building-tickets.md` holds the rules that bind every fix, and names the **release document** and the **layout plan**; read it first. Handed the ticket by `/run-part`, follow its section "In a run" too.

## Steps

1. **Pin the start.** The fixed point is the commit in the ticket's last `Started from commit <sha>` comment. Without one, ask the user.
2. **Review.** Run the `code-review` skill from that commit, with the ticket as the spec. Give the Spec sub-agent the release document, which takes precedence over the spec, the layout plan's sections the ticket cites, if any, and the ticket's comments, so a recorded departure or decision reads as intended; give the Standards sub-agent `CODING_STANDARDS.md`, `docs/agents/building-tickets.md` and `.scratch/freecal/conformance.md`, and ask it for every Conformance Breach the diff adds or ends that the ticket's `Conformance Breaches:` line doesn't name. Ask it too to search by **concept** for comments the diff made untrue: for each behaviour the diff changed, grep the words a comment would describe it with ("holds the recurrence ID", "stops FreeCal"), in files outside the diff as well, and report each comment found that the new code contradicts. For each ADR sentence the diff amends, ask it for every code path the old sentence still governs. New terms stay marked "(new term)" until the user approves them ("Talking to the user" in `CLAUDE.md`).
3. **Settle every finding** as exactly one of:
   - **fixed**: hard violations, missing or partial boxes, and code that looks wrong are always fixed;
   - **declined**: a judgement call or scope-creep finding you weighed and rejected, with the reason;
   - **for review**: a fix would change an ADR, the spec, or the ticket's outcome; leave the code, record it marked "decision, for review" with its strongest con;
   - **follow-up**: work outside the ticket; write it as a new ticket (below).

   Judgement calls and scope creep are yours to decide: fix them or decline them, naming the strongest con of the choice. Done when every finding of both axes has its outcome.
4. **Fix**, following "While building" in `docs/agents/building-tickets.md`, test first with /tdd where a fix changes behaviour.
5. **Follow-up tickets.** Number from the highest in `.scratch/freecal/issues/` plus one, in the format of the other tickets (title, **What to build**, a `Spec: …. ADRs ….` line, `**Blocked by:**`, `**Status:** needs-triage`, `**Effort:**`, `**Version:**`, boxes) and a first comment `From the review of NN.` with the strongest con. A ticket that enforces an invariant picks how by "Invariants" in `CODING_STANDARDS.md`. Its Version is `unassigned`, unless the version under work can't be released without it: then that version, with a row in the release document at its place in the working order. The user promotes it to `ready-for-agent`.
6. **Comment** on the ticket: `<date>: Review of <start>..<HEAD before fixes>.`, then one bullet per fix, decline, decision for review and follow-up, and the new terms.
7. **Finish** per "Finishing" in `docs/agents/building-tickets.md`, with the title `Ticket NN review: <outcome>`.
8. **Report**, for the user to read before the next ticket:
   - every finding with its outcome;
   - the decisions for review, this review's and the ticket's open ones from `/implement-ticket`;
   - the new terms, each with its place (glossary or code only), to approve or change;
   - the Conformance Breaches the ticket and the review added or ended, or none;
   - the follow-up tickets, each with its Version, to promote;
   - a finding whose kind an earlier ticket's review comment already records: name both, and suggest `/retro` on them;
   - the next command. When this ticket is the last of a part in the release document's "How it is built": what its table names for the part, from the part's start commit, told what later tickets still need or delete. When it is the last ticket citing the layout plan: also delete that file and its mentions in `docs/agents/`, the two ticket skills, the release document and code comments (`git grep -n "redesign-layout\|layout plan"`), in the commit of step 7. Otherwise `/implement-ticket` with the first ticket in the release document's working order that is `ready-for-agent` and unblocked; name any row before it that is neither, and why.
