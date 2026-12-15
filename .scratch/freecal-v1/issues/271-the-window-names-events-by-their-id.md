# 271: The window names Events by their ID

**What to build:** Since 270 each Event has its own row in `event_entry`, with an ID that stays for its whole life and is never given out again (ADR 0023, "Event Entries, Entry Versions and Version Spans"): through edits, Undos, redos, syncs and its recurrence ID changing form. The core's interface and the window name Events by it instead of by Combined Event Key (174, 222), so an Exception's name doesn't change when its Recurring Event's start changes its zone or kind (ADR 0022), and the window's refresh of every key it holds (221) goes. Decided with the user on 2026-12-13, from the discussion of 185 (`.scratch/freecal-v1/drop-without-roots.md`).

- **The interface:** every operation of `Core` that names an Event takes its ID, `EventEntryId` (named in 270), the ID of the Event's row in `event_entry`. An Occurrence of a Recurring Event is named by its Event's ID and its recurrence ID, as now by key and recurrence ID. Branded in TypeScript and made in tests with `src/test/ids.ts`; regenerate the types.
- **The window** holds IDs in the open details, the editor and the grid's selection. 221's refresh of keys goes (`details.combinedEventKey = event.combinedEventKey`, `src/lib/windowModel.svelte.ts:403`, and the editor's key, `src/lib/windowDialogs.svelte.ts:194`). The window still reads its whole range after every change (decided 2026-12-13; 223).
- **Writes** that 222 made name the Event by key name it by ID. The Combined Event Key stays inside the core where the Sender and the Incoming Sync need it.
- **A new ID:** moving an Event to another Calendar answers the new Event's ID, as it answers the new key today (174); an Undo of the move brings back the old Event's ID. An ID that names no Event gives the error a stale key gives today.

Spec: "Core application interface"; "Untrusted content". ADRs 0023 ("Event Entries, Entry Versions and Version Spans", Consequences), 0022. Layout: "By phase", 271.

**Blocked by:** 277

**Status:** ready-for-agent

**Effort:** M

- [ ] No type of the core interface names an Event by Combined Event Key; `EventEntryId` in `src/core/types.generated.ts` is the Event's ID
- [ ] With an Exception open in the details and selected in the grid, changing its Recurring Event's start zone leaves both naming it, with no refresh of keys in the window
- [ ] Moving an Event answers the new Event's ID; undoing the move brings back the old one
- [ ] An ID whose Event was dropped gives the not-found error, never another Event
- [ ] 221's refresh of keys is gone
- [ ] An Exception is named by its ID alone; any other Occurrence by its Recurring Event's ID and its recurrence ID, which the window only compares and hands back
- [ ] Changing an Occurrence that becomes an Exception answers the new ID, and the open details and the selection follow it
- [ ] A recurrence ID that names no Occurrence any more, as after a sync changed its Recurring Event's start, is treated as an Occurrence that is gone
- [ ] The core says whether an Event Entry is an Exception; the window no longer asks whether its recurrence ID is empty (`src/lib/EventDetails.svelte:276`)

## Comments

- 2026-12-13 (with the user): code-only names approved: `EventId`, the ID of the Event's row in `event`, and `EventVersionId`, an Event Version's row ID (today's `EventId`). `incoming_version` renamed `incoming_event_version`.
- 2026-12-15 (with the user, from the discussion of 277): the window names Event Entries by `EventEntryId` (279). Strongest con: two kinds of name in the window.
