# 332: A change replaced by the server is shown: the toast and the permanent mark

**What to build:** Where a sync replaced a change of the user's by the server's version (a Server Event Replacement, 189), the user learns of it in two ways (ADR 0027): a toast that stays until it is dismissed, and a permanent mark in the Calendar History, shown in this ticket in the Event's History and by 207 in the Calendar History window. The replaced version can be read there, not restored.

- **What is recorded:** in the Database Transaction of the Incoming Sync Snapshot, or of the closing one of an Outgoing Sync (193), a row for each Event Entry whose change by the user was replaced: the table `server_event_replacement` with the Snapshot and the Event Entry (code only, after the glossary's Server Event Replacement). It copies nothing: the User's Version is the one whose Version Span the Snapshot ended, and where there is none, the user had deleted the Event. It can't be derived later, as the server's marks have moved on. An Event Entry the user hadn't changed gets no row, though its UID was replaced whole. It goes with its Snapshot. The schema is in the baseline (63).
- **Counted by Event:** a UID in one Calendar is one change, however many of its Occurrences the user had changed. Its title is the User's Version's, or the server's where the user had deleted it.
- **The toast:** "Your change to "Standup" was replaced by the server's version." for one, "3 of your changes were replaced by the server's version." for several. For one whose Event the server had deleted: "Your change to "Standup" was lost: the event was deleted on the server." Among several it counts like the others. So the core tells for one which of the two it was. It has no "Show" in 0.1 (366).
  - **It isn't lost.** It stays until dismissed, also while the window was closed to the tray and over a restart: the core keeps up to which Snapshot replacements were dismissed (a value in `app_state`), the window reads what is newer when it opens and on the core's Signal, and dismissing sets it. Replacements of a further sync join the toast shown, so the number is of all not dismissed. Strongest con: one more stored value for one toast; without it a change replaced while FreeCal runs in the tray is told to nobody (ADR 0021).
  - **It has a place of its own** above the other toast, so that a later confirmation or Ctrl+Z's toast doesn't replace it (today there is one place, `src/lib/windowDialogs.svelte.ts`). Announced to screen readers once per change of its text.
- **The mark in the Event's History** (`src/lib/EventDetails.svelte`, `src/lib/historyTexts.ts`): the line of that sync says "Your change was replaced by the server's version", and the line below it is the user's version with its values. An Event deleted on the server has no details to open: in 0.1 its mark is seen in 207's window alone, and its replaced version can't be read in the window until 366. Where its History is shown at all (the Event came back), the line of that sync says "Your change was lost: the event was deleted on the server".
- **The Store Check:** a replacement's Snapshot is an Incoming Sync's and changed that Event Entry's UID.
- **Not here:** restoring (340), Conflicts, a list, a badge or a bar (ADR 0027).

Release: `release-0.1.md`, "What 0.1 includes", "Texts"; US-83. ADRs 0027, 0019, 0021, 0023.

**Blocked by:** 189, 193

**Status:** ready-for-agent

**Effort:** M

**Version:** 0.1

- [ ] A row per Event Entry whose change was replaced, in the same Database Transaction, from an Incoming Sync and from a read-back; none where only the server changed it or both changed it alike (tests against Radicale: an edit, an edit of one Occurrence, a deletion by the user, a deletion on the server)
- [ ] The core tells how many of the user's changes were replaced since the last dismissal, with the title where it is one, and takes the dismissal; both hold over a restart
- [ ] The toast with its three texts, in a place of its own; a further sync's replacements join it; a replacement while the window was closed shows when it opens (component tests on the fake core)
- [ ] The Event's History marks the line, and the user's version can be read below it
- [ ] The Store Check's rule, with a test that breaks it by hand; the types and samples are regenerated; titles are shown as untrusted text

## Comments

- 2026-12-31: written in session 3 of `.scratch/release-0.1-work-plan.md`.
- 2026-12-31: the user approved the table name `server_event_replacement` (code only) and the toast's own place and its stay over a restart.
- 2027-01-02, with the user (architecture review before part C): the number of changes replaced and their title are data of the core, so the Window Model reads them, and dismissing is a write to the core; they don't go through `WindowToast` (360), which holds only messages the window itself has. Stacking the two toasts is this ticket's.
- 2027-01-02, the user, before part C was built:
  - An Event deleted on the server gets a text of its own, in the toast and as the mark (above). Strongest con: the core also tells the window which case it is, and the toast for several still hides the deletions among them.
  - No "Show" in the toast in 0.1, and no way to read the replaced version of an Event the server deleted: both are 366 (0.4). Strongest con: after a toast for several changes the user has to look for them.
