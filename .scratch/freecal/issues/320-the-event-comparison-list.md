# 320: The Event Comparison List

**What to build:** From the Undo and Divergence decisions (2026-12-24 and 2026-12-25, `.scratch/freecal/later/undo-and-conflicts-decisions.md`), split from 316 in batch D7. The dialog for a Divergence over several Events (ADR 0024, "One dialog for every Divergence", "Presets", "Many Events, nested"), window only, on the Divergences 311 answers, one per Calendar and UID.

- **The component** (`src/lib/EventComparisonList.svelte`, new, through the Window Dialogs): titled "Compare 3 Events", takes the Divergences of one action and the labels of its case (316's), and gives back a side per row of every Event, or nothing on Cancel. A caller with one Divergence opens 316 alone; with several, this list. Only its Save writes (the caller's second call, 311): one action, one Snapshot.
- **A line per Event that diverges:** its title, date and Calendar, the Field Groups that differ (316's words), and whether there is a Clash (marked); each set to Theirs, Ours or "select". The UIDs that merged without a Clash are not listed (the merge toast names them).
- **"Select"** opens that Event's Field Group Comparison (316) with OK and Cancel; OK keeps its choices and the line says "mixed" where they aren't all one side, Cancel drops that Event's choices only and the line returns to what it was. "All theirs" and "All ours" set every line.
- **Presets** are 311's per row; a line is preset Theirs, Ours or "mixed" from its rows. **A move or split's UIDs** (311 reports which belong to one action): where one is preset to Theirs for a Clash, every UID of that action is preset to Theirs too; where the chosen sides of such UIDs differ, a line says the Event is left in two places ("'Standup' stays in both 'Work' and 'Team'").
- **The server line:** where the choice is sent, "This changes N Events on the server, for everyone who shares '…'", counted from the lines whose chosen side differs from now in a server Calendar, one line per Calendar.
- **What is lost** is named per line from its rows, as 316 does for one Event.
- **A Save answered with Divergences again** (311's Stale Edit): the list opens again with the new Divergences, the choices of unchanged Events kept.
- **Keyboard and screen reader:** each line a radio group with "select" as a button; Escape closes the open Field Group Comparison first, then the list.
- All text in `src/i18n/en.ts`; titles and Calendar names are untrusted text.

Spec: US-157, US-150, US-73; "Core application interface" (Divergences); "Untrusted content". ADR 0024 ("One dialog for every Divergence"). Layout: "By phase", 320.

**Blocked by:** 316

**Status:** ready-for-agent

**Effort:** M

**Version:** 0.3

- [ ] The list shows several Divergences from the fake core, a line each with title, date, Calendar, the Field Groups that differ and the Clash mark; Save hands back every row's side, Cancel nothing (component tests)
- [ ] "Select" opens 316 for one Event; OK gives "mixed" where the sides differ, Cancel drops only that Event's choices
- [ ] A move's two UIDs: one Clash presets both to Theirs; differing sides give the "stays in both" line
- [ ] The server line counts the Events whose chosen side changes a server Calendar
- [ ] Shown again after a Save answered with Divergences, unchanged Events keeping their choice
- [ ] Keyboard and screen reader as above

## Comments

- 2026-12-25 (batch D7): split from 316, which sized L with the list in it. Inferred in D7, for review: Events merged without a Clash aren't listed, as the merge toast names them; the server line counts only the lines whose chosen side changes something, one line per server Calendar.

2026-12-25: the user approved the component's name `EventComparisonList.svelte` (`src/lib/`), code only.
