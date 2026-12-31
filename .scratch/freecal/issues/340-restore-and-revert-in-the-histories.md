# 340: "Restore this version" and "Revert" in the History windows

**What to build:** The actions of the two Histories, taken out of 207 on 2026-12-31, as 0.1's are to view only (ADR 0027).

- **"Revert"** per line of the Calendar History window (207), a change on the server and a First Sync's too (ADR 0023): 314's Revert Change, which always asks, in the Field Group Comparison (316) for one Event or the Event Comparison List (320) for several, labelled "Now" / "Before", with the line "This changes N Events on the server, for everyone who shares '…'"; with nothing changed since, no list and one "Revert" button (never two dialogs in a row). It is a change of the user's: its toast names it, and Ctrl+Z takes it back. Not offered on a line taken back or one whose every Event is in a Read-only or removed Calendar; Events of a line partly there are left out and named.
- **Restore Version in An Event's History** (`src/lib/EventDetails.svelte`): each earlier version offers "Restore this version" (314), not in a Read-only Calendar; for a Recurring Event a confirmation first, saying the whole series and its events go back as they were and naming what is lost from 314's counts (Exceptions created or changed since; wording open). Its toast names it; Ctrl+Z takes it back.
- **New lines in the window:** a Restore Version naming the Event and the version, a Revert Change naming the Snapshot, the read-only mark's Snapshot (200; wording open), and in an Incoming Sync's line the Events "combined with a change on the server" (198).
- **206's merge toast** gains "Show" for several Server Event Merges, opening the window at that Incoming Sync.
- **A Snapshot dropped** (185; ADR 0023, "Keeping and dropping"): a line that no longer has the versions to revert shows no "Revert".
- **Not here:** Restore Version of a whole Snapshot (declined; Revert Change with "All before" covers most of it).

Spec: US-84, US-148, US-155; "Calendar History"; "Toasts"; "Untrusted content". ADRs 0020 ("Only Ctrl+Z makes Undos; the History windows make actions of the user"), 0023, 0024.

**Blocked by:** 198, 207, 314, 320

**Status:** ready-for-agent

**Effort:** M

**Version:** 0.3

- [ ] "Revert" asks in the Field Group Comparison or the Event Comparison List with the server line, or with one "Revert" button when nothing changed since; it reverts a change on the server and a First Sync too; none on a line taken back or left only in read-only or removed Calendars
- [ ] "Restore this version" in An Event's History, with the Recurring Event's confirmation; none in a Read-only Calendar
- [ ] Restores, Reverts and the read-only mark's Snapshot are lines of their own; an Incoming Sync's names combined Events
- [ ] The merge toast's "Show" opens the window at its Incoming Sync
- [ ] Core tests through the interface, the Store Check after each, including old 134's restore that ends the Conflict, now by Restore Version; component tests on the fake core

## Comments

- 2026-12-31: written in session 3 of `.scratch/release-0.1-work-plan.md`.
