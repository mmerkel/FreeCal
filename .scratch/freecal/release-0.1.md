# FreeCal 0.1

The first version meant for daily use, by its author first: Local Calendars, CalDAV both ways and read-only iCal subscriptions. Agreed with the user on 2026-12-31.

`spec.md` stays the target for 1.0, and the ADRs and `GLOSSARY.md` describe that target too. **For a ticket of 0.1, this file takes precedence over the spec, and ADR 0027 over ADRs 0019, 0020 and 0024.** What an ADR describes and 0.1 leaves out is in the ADR's "Not in 0.1" note. Versions, tags and patch releases: ADR 0026.

## What 0.1 includes

Everything built so far stays, except what "Differences from the spec" and phase A take out. What the tickets below add or change:

- **Calendars:** Local, CalDAV both ways, and **Subscribed Calendars** (`GLOSSARY.md`). A Subscribed Calendar is read-only, is listed in the sidebar group "Subscriptions", and is refreshed hourly and by "Sync now". Its changes are in the Calendar History. Its address is kept in the keyring, as a secret iCal address works like a password, and never reaches the Log or an error text. If a refresh fails, the last Events stay, with a Sync Error.
- **Sync Divergence** (ADR 0027): the server's version wins: for a Recurring Event with all its Exceptions if its own Event Entry differs, otherwise for each Exception on its own. A toast stays until dismissed. The replaced change keeps a permanent mark in the Calendar History, also shown in the Event's History.
- **Undo and redo** (ADR 0027): only without a Divergence; any later change blocks. A toast says so, and the step stays, so older steps are out of reach too. A step over several Events is all or nothing.
- **Stale Edit** (ADR 0027): a notice in the editor as soon as the change arrives. The draft stays editable and selectable, only Save is disabled, and Cancel closes. A stale drag or delete is refused with a toast, and the drag snaps back.
- **Histories:** An Event's History and the Calendar History, to view only.
- **Import:** as it is built today.
- **Mass-Change Guard:** with its "Send" button.
- **Backups:** of Local and CalDAV Calendars, not of Subscribed ones; daily, 14 kept. One Calendar is restored at a time: the user picks a date, sees how many Events are added, changed and removed, and confirms. A deleted Calendar's Backup can be restored into an existing Calendar.
- **Development and production are separate** on one machine (ADR 0005): the installed `.deb` is "FreeCal", a build from the repository "FreeCal Dev", with its own app ID, data directory, keyring entries, autostart and single-instance lock. Development uses only Radicale or test accounts.
- **Packaging:** a `.deb` only.

## Texts

| Where | Text |
|---|---|
| Sync, one change replaced | Your change to "Standup" was replaced by the server's version. |
| Sync, several in one sync, in one toast | 3 of your changes were replaced by the server's version. |
| Sync, one change to an Event the server deleted | Your change to "Standup" was lost: the event was deleted on the server. |
| Undo blocked | Can't undo: "Standup" was changed on the server since. |
| Redo blocked | Can't redo: "Standup" was changed on the server since. |
| Undo of a step partly in a Read-only Calendar | Can't undo: the calendar "Home" is read-only. |
| Undo of a move whose other Calendar was removed | Can't undo: one of its calendars was removed from FreeCal. |
| Editor, Stale Edit | "Standup" was changed meanwhile, so it can't be saved. Copy what you need, then cancel. |
| Stale drag or delete | "Standup" was changed meanwhile. Please try again. |

Ticket 329 checks that a sync is the only possible cause of a blocked Undo. Any other cause gets a text of its own. For a redo, the last two Undo texts begin with "Can't redo".

## Differences from the spec

| Spec | 0.1 |
|---|---|
| Google Accounts (US-6 to US-8, US-80, "Google OAuth") | none |
| ICS feed subscriptions are out of scope | Subscribed Calendars |
| Changes to different parts are combined; a Clash is a Conflict, with badge, list and bar (US-33, US-73 to US-77, US-153, US-157) | the server's version wins, with a toast and a mark |
| An Undo merges or asks, and leaves out what can't be written (US-150) | blocked whole |
| A Stale Edit is combined or asked about (US-156) | refused |
| Restore Version and Revert Change (US-148, US-155) | view only |
| The Calendar History window lists the Events of a sync and filters "only my changes" ("Calendar History") | a line names its Event or how many there are; only the filter by Calendar (366) |
| The Calendar History is kept for 90 days (US-84) | kept whole, nothing is dropped |
| Several Calendars restored at once, each with its Target Calendar (US-90) | one Calendar at a time |
| Import asks: copy, replace or compare (US-97) | as built today |
| Export (US-91 to US-93) | none |
| Reminders (US-101, US-102) | none |
| Attendees (US-151) | none; Events with guests stay read-only |
| The Unsent Mark and the Status Marks of ticket 202, the progress of a sync (US-72, US-152) | what is built today |
| Mark Reconciliation once a week (ticket 195) | none |
| Changes wait when a server starts refusing writes (US-154, ticket 200) | today's behaviour: a Calendar whose server refuses writes is read-only |
| `.rpm` and AppImage (US-114, US-115) | `.deb` only |
| A manual check against a Google test account before each release | against Posteo and Infomaniak |

Also not in 0.1: a copy of the Local Store before migrations.

## Tickets, in working order

The order of the rows is the order of work. Each ticket has the line `**Version:** 0.1`; a check before each commit compares those lines with these tables (`docs/agents/issue-tracker.md`). A ticket marked "reduced" is built only as far as this table says. A ticket that isn't in the table isn't in 0.1.

### A. Simplify first

| Ticket | What 0.1 builds |
|---|---|
| 329 | Undo and redo without merging. Deleted, not switched off: the "asks first" dialog and its answers, the comparison inside Undo, the partial Undo |
| 330 | A Stale Edit is always refused. The combining of a Stale Edit is deleted; the editor's notice and the toast for a drag or delete are added. The check that notices the change stays, and so does the comparison (`compare_event`), which 189 needs |
| 312 | Reduced: each Undo records the one step it took back. The column `snapshot.undo_over_later_change` goes |
| 331 | Development and production are separate (ADRs 0005 and 0006) |
| 243 | `account`, `calendar` and `app_state` are `STRICT` |

### B. Sync

| Ticket | What 0.1 builds |
|---|---|
| 343 | CalDAV Accounts only over `https://`, and no login inside the address |
| 242 | The calendar level of a text isn't kept |
| 186 | Entry Versions carry the Unimplemented Fields |
| 187 | The Sender builds from Entry Versions |
| 188 | The server's Current-Version Mark |
| 282 | An Incoming Sync finds an Exception's Event Entry |
| 189 | The comparison with the server's marks; the server's version wins |
| 192 | An Outgoing Sync sends what differs between the marks |
| 349 | A send whose answer was lost is known as the user's own |
| 193 | One sync activity per Calendar, and the read-back |
| 194 | The First Sync is a Full Fetch |
| 201 | The Mass-Change Guard |
| 203 | Reduced: only "Send" on a paused Calendar, built together with 201 |
| 197 | The round-trip check at fetch |
| 218 | An edited description drops its HTML |
| 18 | Reduced: quitting with unsent changes, without Conflicts as a reason |
| 353 | A resource the server leaves out of an answer isn't lost silently |

**Then a first try against Posteo and Infomaniak**, each with a test calendar, so that surprises show early. No file with real guests is imported there before the check of the user's Google exports (ticket 336, its first two boxes); **ask the user for those `.ics` files when part B is done**.

### C. What the user sees

| Ticket | What 0.1 builds |
|---|---|
| 359 | The layout plan's lasting parts move to the ADRs, the spec and the glossary; its file goes |
| 360 | The toast, and Undo and redo, leave Window Dialogs. With 362 the first to drop if 0.1 takes too long |
| 332 | The toast and the permanent mark for a change replaced by the server |
| 207 | Reduced: the Calendar History window, to view only. If 0.1 takes too long, this is the first to be postponed, as the mark also shows in the Event's History |

### D. Around it

| Ticket | What 0.1 builds |
|---|---|
| 361 | One module settles what a file or a server holds of a UID |
| 362 | One definition of "the same Entry Version" |
| 11 | Reduced: Backups, one Calendar restored at a time |
| 363 | HTTP is a module of its own |
| 364 | The Provider is chosen once |
| 333 | Subscribed Calendars: fetching and storing |
| 334 | Subscribed Calendars in the window |
| 335 | One source for the version (ADR 0026) |
| 28 | Reduced: the `.deb` |
| 347 | The Store Check runs in this `.deb`, for the week of daily use |

### E. Release

| Ticket | What 0.1 builds |
|---|---|
| 336 | The manual test on Posteo and Infomaniak (below) |
| 63 | The migrations are squashed; from here on they are fixed (ADR 0008) |

Then the tag `v0.1.0`.

**The manual test** runs on Posteo **and** Infomaniak, each with its own test calendar:

- Creating, editing, moving and deleting, single and recurring, from both sides, and offline.
- "Save, sync, reopen the editor": if the server rewrites the Event and the editor then says "was changed meanwhile", that is fixed in 0.1.
- "Save, sync, Ctrl+Z": a blocked Undo is accepted in 0.1 and only noted for 0.2 (338).
- Importing a Google export into the test calendar. **First** find out, from the code and with an invented Event whose only guest is an address of the user's own, whether importing Events with attendees makes the server send invitations. An agent also checks the user's Google exports, whose files the user names, for Events that would trigger it. If any would, settle that before any real export is imported.

## How it is built

Rules for the tickets above, kept from the redesign plan (whole: `git show design/before-0.1:.scratch/freecal-v1/redesign-plan.md`). The steps are in `docs/agents/building-tickets.md`, run by `/implement-ticket NN` and `/review-ticket NN`, or for a whole part of the table below by `/run-part <part>`.

- **One ticket at a time,** on `main`, in the order above; no parallel worktrees. One session builds a ticket, a fresh one reviews it, fixes what it finds and writes follow-up tickets as `needs-triage`.
- **Ticket size:** one layer, about 20k tokens to orient and 80k to work, a diff of about 300 to 600 lines; Effort S or M.
- **Ticket text:** the outcome, the boxes, and the tests it switches off or on. ADRs, spec and layout plan are cited, not repeated. A decision in none of them is in the ticket's text, not only in a comment.
- **The sync tickets' target** (modules, types, tables, seams) is `redesign-layout.md`, until 359 moves what lasts of it and deletes it.
- **Between tickets a feature may be missing,** as no real Local Store exists before the tag.
- **After each part below:** `/simplify` on its commits, told what later tickets still need or delete. A part too large for one review is cut.

| Part | Start commit | Then | `/simplify` done up to |
|---|---|---|---|
| A | `42b5fe6` (where the redesign's last `/simplify` ended) | `/simplify` | `d1ecfa3` |
| B, 343 to 189 | `5e8f358` | `/simplify` | `dd6b753` |
| B, 192 to 18 | `ce5f248` (so that `/simplify` covers 242's second build) | `/simplify`, then `/improve-codebase-architecture` over all of B | `ef5c20b` |
| C and D | | `/simplify`, then `/improve-codebase-architecture` | |

The first ticket of a part writes its start commit here, and its `/simplify` the last commit it covered.

## Switched-off tests

A test that can't pass until a later ticket is switched off, naming that ticket, instead of kept green by code nobody wants (form: `docs/agents/building-tickets.md`; `.husky/switched_off_tests.py` checks it). It stays off for at most three or four tickets, and until then the new code is tested at its own seam. The ticket named turns it on, rewrites or deletes it, and has a box for that. All other tests stay green.

| Tests | Off | Until |
|---|---|---|
| `src-tauri/src/keyring.rs`: the one that needs a desktop session's keyring | now | 28 |

## After the tag, by the user

1. Export the calendars from Google.
2. Move the user's own calendars to Posteo or Infomaniak, and the phone with them. Subscribe to those that stay on Google.
3. Mark the calendars read-only in FreeCal for a day or two. Allow writing once everything displays correctly.
4. Use FreeCal daily for a week. What turns up becomes 0.1.1. If all went well, its package is built without the Store Check (347).
5. Write `release-0.2.md` with Claude, in a short grilling: Google or not, what the week showed, the triage of 322, 323 and 338, and 12 and 141 split. It takes over the 0.2 line below and the rules of "How it is built" that still hold.

## Later versions

- **0.2:** first 263, 264 and 265 (Exceptions from a file or a server), which stay in 0.2 even without Google; Google (27, 208, 210 to 214, with the export, 09, which 214 needs, and 365 before 213) and reminders (12, 141) (Google is reconsidered if the user's calendars have all moved to CalDAV); the relaxed Undo rule for a server that rewrites an Event after receiving it (338); tickets 322 and 323, after the open question of `later/occurrence-following-discussion.md` is decided.
- **0.3:** the remaining Divergence work of ADR 0024, decided separately for each of the three kinds after some weeks of use; Restore Version and Revert Change (314, 340); dropping old history (185); the Status Marks (202), which the Conflict list needs. To be discussed with the user before the Undo's part (ticket 313) is built: a move whose other Calendar was removed, which blocks Ctrl+Z for good in 0.1.
- **0.4:** feeds that change their Event IDs at every download (337); the Calendar History window lists a line's Events and opens their Histories, with "Show" in the toast for replaced changes (366); perhaps the time zone a pinned Event came with (346), a fixed order for two Exceptions of one Occurrence (348), the hint on an Event whose rule FreeCal can't expand (350), that rule following a change to or from all-day (345), the Accounts syncing side by side (352), Log lines that repeat on a server without ETags (354), and asking about an open draft when quitting (356, unassigned until decided), all to be triaged.
- **Before 1.0, unassigned:** attendees, time zone settings, Floating Events. Also unassigned, taken out of tickets reduced for 0.1: 339 (the window's part of refused writes), 341 (several Calendars restored at once), 342 (`.rpm` and AppImage). And 357 (a write the server finishes late), to be triaged.

The `**Version:**` line of each ticket decides; this list only sums up.

## Settled when the tickets were written

- **208 and 200 aren't in 0.1.** Today's way of adding server Calendars still works after 194, which now also keeps the sidebar's "Loading for the first time…" and "Not loaded yet", as 202 isn't in 0.1 either.
- **What was decided on 2026-12-31** about a step partly in a read-only or removed Calendar and about a blocked redo is in 329, and about an edit made while the previous one is being sent in 193.
