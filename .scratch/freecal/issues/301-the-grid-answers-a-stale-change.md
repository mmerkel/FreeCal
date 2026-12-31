# 301: The grid answers a stale change

**What to build:** From the grilling of 298 (with the user, 2026-12-22, Q27), split from 291 to keep each within one context window; rewritten 2026-12-25 for the Undo and Divergence decisions (`.scratch/freecal/later/undo-and-conflicts-decisions.md`). The grid's part of answering a Stale Edit (ADR 0019, "A Stale Edit is no Conflict"; ADR 0024, "A Save over a changed Event is a Stale Edit"); the editor's is 291, the core's 311 and 306.

- **A drag or resize on a stale read:** merged, the Occurrence stays where it was dropped and 291's toast names the other change. On a Clash nothing is written and the Field Group Comparison (316) opens, labelled "Changed meanwhile" / "Your edit", the times' rows preset to "Changed meanwhile" and marked; the Event Comparison List (320) for a drag that moves across Calendars or splits a series ("this and following"). Save writes through 311's second call; Cancel leaves the Event as it is now, and the grid shows it there. The editor isn't opened: one place for the question.
- **A delete on a stale read:** against a change meanwhile it is a whole-Event Clash, asked in the same dialog ("deleted" against "changed meanwhile"); against nothing changed there, or a deletion meanwhile, it goes ahead (306).
- **A count refused** (the Scope Prompt's counts on a read the core refuses, 311): says why in a toast ("“Standup” may have changed meanwhile; look at it again") and reads again; the Scope Prompt closes.
- **Deleted meanwhile** under a drag: a whole-Event row; choosing "Your edit" brings the Event back with its UID at the dropped times.
- All text in `src/i18n/en.ts`; Event titles are untrusted text.

Spec: US-156, US-157; "Creating and editing Events". ADRs 0019, 0024, 0021. Layout: "By phase", 301.

**Blocked by:** 291

**Status:** ready-for-agent

**Effort:** S

**Version:** 0.3

- [ ] A drag on a stale read that merges stays where dropped and shows the toast (a window test)
- [ ] A drag on a Clash opens the Field Group Comparison; Save writes, Cancel shows the Event as it is now; a drag of "this and following" on a Clash opens the Event Comparison List (window tests on the fake core)
- [ ] A stale delete against a change meanwhile asks in the dialog; one against nothing changed goes ahead
- [ ] A refused count says why, reads again and closes the Scope Prompt (a window test)
- [x] The questions above decided and recorded here

## Comments

**2026-12-22, from the grilling after 302:** `changedSinceRead` gains a third `meanwhile`, `unknown`: the core can't tell what changed (the read is older than 90 days, or names a Snapshot that doesn't exist). Word it plainly, e.g. "“Standup” may have changed meanwhile; look at it again", with no "Save mine anyway". Tickets 303 to 306 change how a read is named; the window still hands back the reference it got.


**2026-12-25, rewritten for the Undo and Divergence decisions** (batch D7 of `.scratch/freecal/later/undo-and-conflicts-decisions.md`; approved by the user in D4): a drag on a stale read no longer opens the editor with the drag in its draft; a Clash asks in the Field Group Comparison (316, or 320 for several UIDs), as the glossary's Stale Edit says. A stale delete is compared too (306). The comment above this one (2026-12-22) stands only for a read the core refuses. Inferred in D7, for review: Cancel in the dialog after a drag leaves the Event as it is now, the drag dropped.

- 2026-12-31 (session 3 of the 0.1 plan): Not in 0.1 (`release-0.1.md`): every Stale Edit is refused (330), and the code that combined one is deleted (tag `design/before-0.1`). This ticket's "today" is that code; check its premises against 330 before starting. Whether it is built is decided after some weeks of daily use (ADR 0027).
