# 339: The "writes refused" bar, and the read-only mark's confirmation

**What to build:** The window's part of ticket 200, taken out of 203 on 2026-12-31, as 200 and 202 aren't in 0.1. The window's part of old ticket 166 (`git show design/snapshot-line:.scratch/freecal-v1/issues/166-writes-refused-waits-like-offline.md`).

- **Writes refused (200):** a bar across the top of the window while any Calendar has the Sync Error "writes refused", naming the Calendar (or how many), with "Stop waiting and mark read-only", which sets the mark (200). It takes its height from the content below and covers nothing; it can't be dismissed and goes with the Sync Error. The Sync Error mark's click (202) shows the same message and action. 206's Conflict bar reuses this bar's component.
- **The confirmation of the read-only mark,** for the bar and for "Mark read-only" in the Calendar's menu alike, counts with 200's numbers of waiting Events and open Conflicts, naming only those not zero: “Discard 3 unsent changes and close 1 Conflict with the server's version in “Work”, and mark it read-only?” (spec: "Writability"); from the bar it adds “You can remove the mark once the server accepts changes again.” Where both are zero, the menu sets the mark without asking. On confirm, 200's call.
- **Removing the read-only mark** where the server can't be reached or says no shows 200's error: “Can't reach the server; try again when “Work” is online”, or that the server still refuses changes.
- **"Send" (203) moves** to the Sync Error mark's click as well.
- **Through the Window Dialogs** (`src/lib/windowDialogs.svelte.ts`); all text in `src/i18n/en.ts`; Calendar names are untrusted text, shown as text only. The fallback text of 200 goes.

Spec: US-16, US-19, US-78, US-86, US-87, US-154; "Writability"; the status indicator under the frontend; "Untrusted content". ADR 0019 ("When the server refuses changes", "Consequences").

**Blocked by:** 200, 202, 203

**Status:** ready-for-agent

**Effort:** S

**Version:** unassigned

- [ ] The bar shows while any Calendar's writes are refused, names the Calendar or the count, and goes with the Sync Error
- [ ] "Stop waiting and mark read-only" and "Mark read-only" in the Calendar's menu ask first with the counts of waiting changes and open Conflicts, or not at all where both are zero, then call the core
- [ ] Removing the mark shows the core's error when the server can't be reached or says no
- [ ] The fallback text of 200 is gone
- [ ] Component tests on the fake core for each rule; one look in the real window (`run-freecal`)

## Comments

- 2026-12-31: written in session 3 of `.scratch/release-0.1-work-plan.md`.
