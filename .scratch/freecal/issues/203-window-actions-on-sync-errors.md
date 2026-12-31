# 203: "Send" on a paused Calendar

**What to build:** **Reduced for 0.1** (`release-0.1.md`), built together with 201: the words and the action for the Sync Error kind that 201 adds to the core. The window's part of old ticket 22 (`git show design/snapshot-line:.scratch/freecal-v1/issues/22-mass-change-guard.md`). The "writes refused" bar and the read-only mark's confirmation are 339.

- **Paused (201):** where the sidebar shows a Calendar's Sync Error today (`src/lib/Sidebar.svelte`, `src/lib/syncDisplay.svelte.ts`), it says "Paused: 120 Events would be deleted on the server" with the numbers to change and delete, and offers "Send", which calls 201's call for that Calendar. An Event's details give the reason "paused" in plain words. A refused "Send" (the Calendar is no longer paused) reads the Sync Status again and shows nothing more.
- **Through the Window Dialogs** (`src/lib/windowDialogs.svelte.ts`); all text in `src/i18n/en.ts`; Calendar names are untrusted text, shown as text only. The fallback text of 201 goes.

Spec: US-98; the status indicator under the frontend; "Untrusted content". ADR 0019 ("The Mass-Change Guard"). Layout: "By phase", "P5 and P6".

**Blocked by:** 201

**Status:** ready-for-agent

**Effort:** S

**Version:** 0.1

- [ ] A paused Calendar's Sync Error shows the numbers and "Send", which calls the core; an unsent Event's reason says paused
- [ ] A refused "Send" reads the Sync Status again and shows nothing more
- [ ] The fallback text of 201 is gone
- [ ] Component tests on the fake core for each rule; one look in the real window (`run-freecal`)

## Comments

- 2026-12-25 (with the user): a Calendar with the read-only mark has no Unsent Change and no open Conflict (ADR 0019, "When the server refuses changes"), so setting the mark from the Calendar's menu (120's) asks as the bar does, and "Stop waiting" on a Calendar already marked goes.
- 2026-12-31 (session 3 of the 0.1 plan): reduced to "Send"; the rest is 339.
