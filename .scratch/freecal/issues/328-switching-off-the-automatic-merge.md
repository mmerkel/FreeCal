# 328: Switching off the automatic merge

**Idea:** A setting that turns off the automatic merge (v1's ADR 0024, "Automatic merge, always"). Off, every User-Triggered Divergence (an Undo, a redo, Revert Change, a Stale Edit) opens the Field Group Comparison, even where nothing clashes, every row preset as the merge would take it; and every Sync Divergence becomes a Conflict, the whole UID showing the Server Version until the user resolves it. Perhaps a separate option for the sync, as a Conflict costs more than a dialog.

**Where it came from:** the Undo and Divergence decisions (with the user, 2026-12-24, `.scratch/freecal/later/undo-and-conflicts-decisions.md`, decision 4): considered for v1 and kept for v2, to see first how merges turn out in practice. The times no longer clash with the other Field Groups (decision 5), so more merges happen than before.

**What it needs:** only the rule of each case changes, nothing after it. v1's tickets that build a merge say so (306, 307, 308, 309, 311, 313, 314, and 198, 199): this ticket may assume nothing beyond the comparison's rows. The Conflict list, the Field Group Comparison and the Conflict banner (v1's 191, 199, 205, 316) assume no Clash in a Conflict, so a Conflict without one shows its rows as any. The Incoming Sync's plan (v1's 189, 198) gains the branch that makes a Conflict where it would merge.

**Strongest con:** a Conflict for every shared Calendar's ordinary case (one moves an Event, another adds its agenda), which v1's rule was changed to avoid; and one setting more whose effect is hard to explain.

**Condition:** merges that turned out wrong, seen in feedback.

**Status:** needs-triage

**Effort:** M

**Version:** unassigned

**Blocked by:** none
