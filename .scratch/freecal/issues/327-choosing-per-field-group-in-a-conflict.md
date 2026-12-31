# 327: Choosing per Field Group in a Conflict

**Idea:** The Conflict view (v1's 205) lets the user resolve a Conflict per Field Group instead of whole: "the server's time, my location". The result is a Snapshot of the user's own combining both sides, which resolves the Conflict as any change does (ADR 0019).

**Where it came from:** the grilling of ticket 298 of `.scratch/freecal` (with the user, 2026-12-22), Q16 (a). Not in v1: "Keep" and "Restore my version", with editing afterwards, cover it in two steps, and 205's view already marks what each side changed.

**What it needs:** the view of two sides gains a choice per clashing group; the core a call taking the chosen groups, computed by the comparison's winning by Field Group (v1's 300) per group. The same choice could serve the Editor Notice's "Compare" on a Stale Edit (v1's 291 and 205).

**Strongest con:** a dialog with a choice per group per Occurrence gets long on a Recurring Event; it would need a default and a way to choose "all mine" or "all the server's" at once.

**Condition:** users resolving Conflicts by restoring and then editing again, seen in feedback.

**Status:** wontfix

**Effort:** M

**Blocked by:** none

## Comments

- 2026-12-25 (batch D7 of `.scratch/freecal/later/undo-and-conflicts-decisions.md`): wontfix: the Field Group Comparison (v1's 316, with 191 and 205) brings choosing per Field Group into v1, for every Divergence and every Conflict, with "All server" and "All yours" and presets, as this ticket's con asked.
