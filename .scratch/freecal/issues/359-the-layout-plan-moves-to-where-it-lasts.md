# 359: The layout plan moves to where it lasts, and its file goes

**What to build:** `.scratch/freecal/redesign-layout.md` was the target of the sync tickets. They are built and reviewed, so what of it still holds moves to the documents that stay, and the file is deleted. Documents only, no code.

| What | Where to |
|---|---|
| Why an Incoming Sync plans first and then writes; why it fetches before the Database Transaction; that its writer never moves the server's marks alone | ADR 0019 or 0027, whichever already speaks of it |
| The table from the outcomes of `compare_event` to what the plan does, with why `Combined` is still replaced by the server's version | ADR 0027 |
| The reasons for the end-state tables, where ADR 0023 doesn't give them yet | ADR 0023 |
| The seams tests are written at, and the regression net | the spec, "Testing Decisions" |
| The table `server_event_replacement` and what writes it ("By ticket", 332) | ticket 332 |
| The terms Entry Version Content (`EntryVersionContent`), Event Comparison (`compare_event`) and Base/Ours/Theirs | `GLOSSARY.md`, "Internals" (approved) |
| Where the file can still be read: this one at the commit before its deletion, the merging design's at `git show design/before-0.1:.scratch/freecal-v1/redesign-layout.md` | `release-0.1.md`, "How it is built" |

Check each part against the code before moving it: where the two differ, the code as reviewed counts. Move nothing that the target already says.

Release: `release-0.1.md`, "How it is built". ADRs 0019, 0023, 0027.

**Blocked by:** none

**Status:** ready-for-agent

**Effort:** S

**Version:** 0.1

- [ ] Each part of the table is in its place, or was there already; the glossary has the three terms
- [ ] `redesign-layout.md` is deleted; no mention of it as a living file is left in `docs/agents/`, the skills `implement-ticket`, `review-ticket` and `run-part`, `release-0.1.md` or comments in the code
- [ ] `docs/agents/building-tickets.md` says what a `Layout:` line in a ticket of a later version means (the merging design's plan, at the tag above), and no longer asks for departures to be written into a layout plan
- [ ] Done tickets and `later/` keep their mentions, as history

## Comments

- 2027-01-02, with the user: from the architecture review before part C (`/improve-codebase-architecture`, grilled candidate by candidate).
