# 319: An Event's History shows the Field Group Comparison's rows

**What to build:** From the review of 302 (decided with the user, 2026-12-25). An Event's History names what changed by its own groups (`ShownGroup`, `FieldGroupChange`, `ScheduleShown`, `core/src/history/event_history.rs`), beside the comparison's `FieldGroup` (`core/src/comparison/mod.rs`) that the Stale Edit, the Undo and the Server Event Merge use. From 307 the times are no Field Group but the Occurrence part and the duration, so the two drift apart. An Event's History takes the rows and the words of the Field Group Comparison (316) instead, so the user reads one vocabulary everywhere.

- **The rows:** each line of An Event's History is a Two-Way Comparison of that version against the one before, narrowed to the Event Entry the line is of: its rows are the parts where the two differ (the Occurrence part, the Repeat Rule Clash row, each Field Group, the whole-Event row for a creation or a deletion), as the core reports them for the Field Group Comparison. An Exception's lines from before it existed are its Recurring Event's, narrowed to that Event Entry. The oldest line ("since before <date>") stays as it is, as no earlier version is kept.
- **The Unimplemented Fields** are shown as the dialog shows them: in the row of the Field Group they belong to, and those of no Managed Field's group in "Other details", property names and values as text, diffed line by line. This replaces 186's "changed in fields FreeCal doesn't show".
- **Collapsible:** each line starts collapsed, with a summary naming the rows that differ in the words the dialogs use (decision 17, "What is lost is named from the rows"); opened, it shows the Field Group Comparison's rows read-only, through the same component. The core gives every line's rows with An Event's History in one read; the window keys the open lines by their Snapshot, so a refresh keeps them open. Keyboard and screen reader: a disclosure with `aria-expanded`, focus kept across a refresh.
- **Goes:** `ShownGroup`, `FieldGroupChange`, `ScheduleShown`, `field_group_changes` and the History's "changed only in what isn't shown" line where a row shows the change; the window's History texts (`src/lib/historyTexts.ts`, `EventDetails.svelte`, `src/i18n/en.ts`) give way to the dialog's.
- **Runs after 316**, the Field Group Comparison, and after 186, its interim History line.

Spec: US-148; "Calendar History". ADRs 0018, 0023 ("An Event's History"), 0024. Layout: "By phase", 319.

**Blocked by:** 186, 311, 316

**Status:** ready-for-agent

**Effort:** M

**Version:** 0.3

- [ ] Each line of An Event's History is the Two-Way Comparison of its version against the one before, narrowed to its Event Entry, with the rows the Field Group Comparison has (tests through the core interface: a move, a change of length, a title, a rule, a creation, a deletion, an Exception's line from before it existed)
- [ ] The Unimplemented Fields shown in their Field Group's row or in "Other details", as the dialog shows them (test with a hostile property value, shown as text)
- [ ] Lines collapsed by default with the summary, opened to the read-only rows through the Field Group Comparison's component; an open line stays open across a refresh; `aria-expanded` and focus (window tests)
- [ ] `ShownGroup`, `FieldGroupChange`, `ScheduleShown` and `field_group_changes` gone; the types regenerated (`FREECAL_WRITE_TYPES=1 cargo test -p freecal-core`) and the fake core's samples
- [ ] `GLOSSARY.md`'s "An Event's History" names the rows that differ in place of "the Field Groups that changed with their old and new values"

## Comments

From the review of 302. Strongest con: it waits for 316, late in the order; until then An Event's History keeps its own groups and 186's "changed in fields FreeCal doesn't show".

Decided with the user (2026-12-25): the History uses the Field Group Comparison's rows and words, not only its Field Groups, in a collapsible form. Strongest con: the values are one click away, where today the History shows the old and new title at once. The content of the Unimplemented Fields is shown as the dialog shows it, not "changed in fields FreeCal doesn't show". Strongest con: a server that rewrites its own `X-` properties on every sync fills Histories with lines of raw property names and values the user can't act on; collapsed, each takes one line.

Blocked by 311 (the Two-Way Comparison) and 186 (its interim History line); 316 doesn't exist yet, so D7 adds it.

2026-12-25 (batch D7 of `.scratch/freecal/later/undo-and-conflicts-decisions.md`): blocked by 316; placed in "By phase" after 186, which comes after 316 in P2, so it runs after both.
