# 338: A relaxed Undo rule for a server that rewrites Events

**Idea:** On a server that rewrites an Event after receiving it, the server's form arrives as an Incoming Sync Snapshot after every edit (193), so Ctrl+Z is blocked after each sync (329, ADR 0027). A relaxed rule would let the Undo through where the only later change is the server's own form of what FreeCal sent.

**Where it came from:** the plan for 0.1 (with the user, 2026-12-31). 0.1 accepts the block; the manual test on Posteo and Infomaniak (336) says whether it happens on the servers in use.

**Questions for the triage:** Does it happen at all (336's findings)? How does FreeCal know that the difference is the server's form and not someone else's change that the read-back found: only a change taken in from a read-back, or only in fields the user didn't change? Is the state before the step then sent as it was, and rewritten again? Does it need anything stored that 0.1 doesn't store, since what the read-back took in has no origin of its own (193)?

**Strongest con:** a colleague's change made in the seconds between sending and reading back can't be told from the server's form, and the Undo would take it back unseen. ADR 0024's merge, if it is built for the Undo (313), makes the rule unnecessary.

**Blocked by:** 329, 193

**Status:** needs-triage

**Effort:** S

**Version:** 0.2

## Comments

- 2026-12-31: written in session 3 of `.scratch/release-0.1-work-plan.md`.
