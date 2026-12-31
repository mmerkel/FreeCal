# FreeCal 0.1

The first version meant for daily use, by its author first: Local Calendars, CalDAV both ways and read-only iCal subscriptions. Agreed with the user on 2026-12-31.

`spec.md` stays the target for 1.0, and the ADRs and `GLOSSARY.md` describe that target too. **For a ticket of 0.1, this file takes precedence over the spec, and ADR 0027 over ADRs 0019, 0020 and 0024.** What an ADR describes and 0.1 leaves out is in the ADR's "Not in 0.1" note. Versions, tags and patch releases: ADR 0026.

## What 0.1 includes

Everything built so far stays, except what "Differences from the spec" and phase A take out. What the tickets below add or change:

- **Calendars:** Local, CalDAV both ways, and **Subscribed Calendars** (`GLOSSARY.md`). A Subscribed Calendar is read-only, is listed in the sidebar group "Subscriptions", and is refreshed hourly and by "Sync now". Its changes are in the Calendar History. Its address is kept in the keyring, as a secret iCal address works like a password, and never reaches the Log or an error text. If a refresh fails, the last Events stay, with a Sync Error.
- **Sync Divergence** (ADR 0027): the server's version wins, including all changed Occurrences of the Event. A toast stays until dismissed. The replaced change keeps a permanent mark in the Calendar History, also shown in the Event's History.
- **Undo and redo** (ADR 0027): only without a Divergence; any later change blocks. A toast says so, and the step stays, so older steps are out of reach too. A step over several Events is all or nothing.
- **Stale Edit** (ADR 0027): a notice in the editor. The draft stays editable and selectable, only Save is disabled, and Cancel closes. A stale drag or delete is refused with a toast, and the drag snaps back.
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
| Undo blocked | Can't undo: "Standup" was changed on the server since. |
| Redo blocked | Can't redo: "Standup" was changed on the server since. |
| Undo of a step partly in a Read-only Calendar | Can't undo: the calendar "Home" is read-only. |
| Undo of a move whose other Calendar was removed | Can't undo: one of its calendars was removed from FreeCal. |
| Editor, Stale Edit | "Standup" was changed meanwhile, so it can't be saved. Copy what you need, then cancel. |
| Stale drag or delete | "Standup" was changed meanwhile. Please try again. |

The Undo ticket checks that a sync is the only possible cause of a blocked Undo. Any other cause gets a text of its own. For a redo, the last two Undo texts begin with "Can't redo".

## Differences from the spec

| Spec | 0.1 |
|---|---|
| Google Accounts (US-6 to US-8, US-80, "Google OAuth") | none |
| ICS feed subscriptions are out of scope | Subscribed Calendars |
| Changes to different parts are combined; a Clash is a Conflict, with badge, list and bar (US-33, US-73 to US-77, US-153, US-157) | the server's version wins, with a toast and a mark |
| An Undo merges or asks, and leaves out what can't be written (US-150) | blocked whole |
| A Stale Edit is combined or asked about (US-156) | refused |
| Restore Version and Revert Change (US-148, US-155) | view only |
| The Calendar History is kept for 90 days (US-84) | kept whole, nothing is dropped |
| Several Calendars restored at once, each with its Target Calendar (US-90) | one Calendar at a time |
| Import asks: copy, replace or compare (US-97) | as built today |
| Export (US-91 to US-93) | none |
| Reminders (US-101, US-102) | none |
| Attendees (US-151) | none; Events with guests stay read-only |
| The Unsent Mark and the Status Marks of ticket 202, the progress of a sync (US-72, US-152) | what is built today |
| Mark Reconciliation once a week (ticket 195) | none |
| Changes wait when a server starts refusing writes (US-154, ticket 200) | today's behaviour (see "Open") |
| `.rpm` and AppImage (US-114, US-115) | `.deb` only |
| A manual check against a Google test account before each release | against Posteo and Infomaniak |

Also not in 0.1: a copy of the Local Store before migrations.

## Tickets, in working order

The order of the rows is the order of work. "New" tickets get their number when they are written. A ticket marked "reduced" is built only as far as this table says. A ticket that isn't in the table isn't in 0.1.

### A. Simplify first

| Ticket | What 0.1 builds |
|---|---|
| New | Undo and redo without merging. Deleted, not switched off: the "asks first" dialog and its answers, the comparison inside Undo, the partial Undo |
| New | A Stale Edit is always refused. The combining of a Stale Edit is deleted; the editor's notice and the toast for a drag or delete are added. The check that notices the change stays, and so does the comparison (`compare_event`), which 189 needs |
| 312 | Reduced: each Undo records the one step it took back. The column `snapshot.undo_over_later_change` goes |
| New | Development and production are separate (ADRs 0005 and 0006) |
| 243 | `account`, `calendar` and `app_state` are `STRICT` |

### B. Sync

| Ticket | What 0.1 builds |
|---|---|
| 242 | The calendar level of a text isn't kept |
| 186 | Entry Versions carry the Unimplemented Fields |
| 187 | The Sender builds from Entry Versions |
| 188 | The server's Current-Version Mark |
| 282 | An Incoming Sync finds an Exception's Event Entry |
| 189 | The comparison with the server's marks; the server's version wins |
| 192 | An Outgoing Sync sends what differs between the marks |
| 193 | One sync activity per Calendar, and the read-back |
| 194 | The First Sync is a Full Fetch |
| 201 | The Mass-Change Guard |
| 203 | Reduced: only "Send" on a paused Calendar, built together with 201 |
| 197 | The round-trip check at fetch |
| 218 | An edited description drops its HTML |
| 18 | Reduced: quitting with unsent changes, without Conflicts as a reason |

**Then a first try against Posteo and Infomaniak**, each with a test calendar, so that surprises show early.

### C. What the user sees

| Ticket | What 0.1 builds |
|---|---|
| New | The toast and the permanent mark for a change replaced by the server |
| 207 | Reduced: the Calendar History window, to view only. If 0.1 takes too long, this is the first to be postponed, as the mark also shows in the Event's History |

### D. Around it

| Ticket | What 0.1 builds |
|---|---|
| 11 | Reduced: Backups, one Calendar restored at a time |
| New | Subscribed Calendars, probably two tickets: fetching and storing; the window |
| New | One source for the version (ADR 0026) |
| 28 | Reduced: the `.deb` |

### E. Release

| Ticket | What 0.1 builds |
|---|---|
| New | The manual test on Posteo and Infomaniak (below) |
| 63 | The migrations are squashed; from here on they are fixed (ADR 0008) |

Then the tag `v0.1.0`.

**The manual test** runs on Posteo **and** Infomaniak, each with its own test calendar:

- Creating, editing, moving and deleting, single and recurring, from both sides, and offline.
- "Save, sync, reopen the editor": if the server rewrites the Event and the editor then says "was changed meanwhile", that is fixed in 0.1.
- "Save, sync, Ctrl+Z": a blocked Undo is accepted in 0.1 and only noted for 0.2.
- Importing a Google export into the test calendar. **First** find out, from the code and with an invented Event whose only guest is an address of the user's own, whether importing Events with attendees makes the server send invitations. If it does, settle that before any real export is imported.

## After the tag, by the user

1. Export the calendars from Google.
2. Move the user's own calendars to Posteo or Infomaniak, and the phone with them. Subscribe to those that stay on Google.
3. Mark the calendars read-only in FreeCal for a day or two. Allow writing once everything displays correctly.
4. Use FreeCal daily for a week. What turns up becomes 0.1.1.

## Later versions

- **0.2:** Google and reminders (Google is reconsidered if the user's calendars have all moved to CalDAV); the relaxed Undo rule for a server that rewrites an Event after receiving it; tickets 322 and 323, after the open question of `occurrence-following-discussion.md` is decided.
- **0.3:** the remaining Divergence work of ADR 0024, decided separately for each of the three kinds after some weeks of use; Restore Version; dropping old history (ticket 185). To be discussed with the user before the Undo's part (ticket 313) is built: a move whose other Calendar was removed, which blocks Ctrl+Z for good in 0.1.
- **0.4:** feeds that change their Event IDs at every download.
- **Before 1.0, unassigned:** attendees, time zone settings, Floating Events.

## Open

To be settled when the tickets are written:

- **Assumed:** 208 (the dialog choosing server Calendars) and 200 (refused writes wait as if offline) aren't in 0.1. Check that today's way of adding server Calendars still works after 194.

Decided on 2026-12-31, to be written into the tickets:

- **An Undo or redo of a step partly in a read-only or removed Calendar** is blocked whole, with a text of its own. For a removed Calendar this concerns moves, as only a move still shows that its other side is gone: removing a Calendar deletes its part of the Calendar History (ADR 0023). Of an import into several Calendars, one of them removed since, only the rest is left, and is taken back as a whole step. The block by a removed Calendar is permanent in 0.1; what a later version does is to be discussed (ticket 313).
- **A blocked redo** has a text of its own.
- **An edit made while the previous one is being sent** needs no rule of its own (193): the server's answer is compared with what was sent. If the server stored it unchanged, only the user has changed the Event, and the newer edit is sent next. If the server rewrote it, both sides changed it, and the server's version wins, with the toast and the mark (ADR 0027, "Consequences").
