# 301: The grid answers a stale change

**What to build:** From the grilling of 298 (with the user, 2026-12-22, Q27), split from 291 to keep each within one context window. The grid's part of answering a Stale Edit (ADR 0019, "A Stale Edit is no Conflict"); the editor's is 291, the core's 302.

- **A drag or resize on a stale read:** combined, the Occurrence stays where it was dropped and 291's toast names the other change. Refused with clashing Field Groups or "deleted meanwhile", the editor opens with the drag's times in its draft and 291's Editor Notice: one place for the question, and the drag isn't lost. The case that found it (291): a single Event that got a repeat rule from a sync and is dragged before the grid reads again is refused, opens the editor, and the next drag asks the Scope Prompt.
- **The editor with a draft from outside:** the editor opens with given times over the Occurrence's (`src/lib/EventEditor.svelte`), its Save handing the reference the grid read.
- **A refused delete or count** says why in a toast ("“Standup” changed meanwhile; look at it again") and reads again; the Scope Prompt closes.
- All text in `src/i18n/en.ts`; Event titles are untrusted text.

Spec: US-156; "Creating and editing Events". ADRs 0019, 0021. Layout: "By phase", 301.

**Blocked by:** 291

**Status:** ready-for-agent

**Effort:** S

- [ ] A drag on a stale read that combines stays where dropped and shows the toast (a window test)
- [ ] A drag refused with a clash or "deleted meanwhile" opens the editor with the dragged times and the Notice; a single Event that got a repeat rule then asks the Scope Prompt (window tests)
- [ ] A refused delete or count says why, reads again and closes the Scope Prompt (a window test)
- [x] The questions above decided and recorded here

**2026-12-22, from the grilling after 302:** `changedSinceRead` gains a third `meanwhile`, `unknown`: the core can't tell what changed (the read is older than 90 days, or names a Snapshot that doesn't exist). Word it plainly, e.g. "“Standup” may have changed meanwhile; look at it again", with no "Save mine anyway". Tickets 303 to 306 change how a read is named; the window still hands back the reference it got.
