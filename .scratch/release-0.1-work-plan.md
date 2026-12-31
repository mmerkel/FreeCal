# Work plan for FreeCal 0.1

Agreed with the user in a grilling on 2026-12-31. This file carries the decisions until sessions 1–4 have moved them into `release-0.1.md`, the ADRs and the tickets; then delete it.

The state before all of this has the local tag `design/before-0.1` (commit 4311f54).

## Decisions

### Versions and Git

- The first functioning version is 0.1.0. Bug fixes are 0.1.x, features 0.2.0 and so on. No `-beta` or `-rc`. What 1.0.0 requires is open.
- A patch release changes no schema.
- Work happens on `main`; a release is the tag `vX.Y.Z`. Fixes go to `main` first. Only if `main` can't be released: `release/0.1` from the tag, with `git cherry-pick -x`. 0.1 is no longer maintained once 0.2.0 is out.
- The version has one source, or a check that `package.json`, `Cargo.toml` and `src-tauri/tauri.conf.json` agree.

### In 0.1

- **Calendars:** Local, CalDAV both ways, and **Subscribed Calendars** (approved glossary term): read-only iCal subscriptions, in the sidebar group "Subscriptions", refreshed hourly and by "Sync now", their changes in Calendar History. The address is kept in the keyring, as a secret iCal address works like a password; it never reaches the Log or an error text. If a refresh fails, the last Events stay, with a Sync Error.
- **Sync Divergence:** the server's version wins, including all changed Occurrences of the Event. A toast stays until dismissed, and the replaced change keeps a permanent mark in Calendar History, also shown in the Event's History.
- **Undo and redo:** only without a Divergence, by the strict rule (any later change blocks). Otherwise a toast; the step stays, so older steps are out of reach too. A step over several Events is all or nothing.
- **Stale Edit:** a notice in the editor; the draft stays editable and selectable, only Save is disabled, Cancel closes. A stale drag or delete is refused with a toast, and the drag snaps back.
- **Histories:** Event History and Calendar History, view only.
- **Safety:** import as it is; the Mass-Change Guard with its "Send" button; Backups of Local and CalDAV Calendars, daily, 14 kept, not of Subscribed Calendars. One Calendar is restored at a time: pick a date, see how many Events are added, changed and removed, confirm. A deleted Calendar's Backup can be restored into an existing Calendar.
- **Development and production are separate** on one machine: the installed `.deb` is "FreeCal", a build from the repo is "FreeCal Dev", with its own app ID, data directory, keyring entries, autostart and single-instance lock. Development uses only Radicale or test accounts.
- **Packaging:** a `.deb` only.

### Not in 0.1

Google sync, reminders, attendees, merging of any kind, "Restore this version", Revert Change, a copy of the Local Store before migrations, dropping old history, export, status marks and sync progress (202), `.rpm` and AppImage.

### Texts

- Sync: "Your change to "Standup" was replaced by the server's version." Several in one sync share a toast: "3 of your changes were replaced by the server's version."
- Undo: "Can't undo: "Standup" was changed on the server since." The Undo ticket checks that a sync is the only possible cause; if not, the other cause gets its own text.
- Editor: ""Standup" was changed meanwhile, so it can't be saved. Copy what you need, then cancel."
- Drag or delete: ""Standup" was changed meanwhile. Please try again."

### Later versions

- **0.2:** Google and reminders (reconsider Google if the user's calendars have all moved to CalDAV); the relaxed Undo rule for a server that rewrites an Event after receiving it; tickets 322 and 323.
- **0.3:** the remaining Divergence work, decided separately for each of the three kinds after some weeks of use; Restore Version; dropping old history.
- **0.4:** feeds that change their Event IDs at every download.
- **Before 1.0, unassigned:** attendees, time zone settings, floating Events.

The existing ADRs stay the target. Those 0.1 departs from get a short "Not in 0.1" note.

## Preparation: one session each, no code changes except paths

### 1. `main` and the folder (done 2026-12-31)

- Fast-forward `main` to the current branch and check it out (0 behind on 2026-12-31). Push only when asked.
- `git mv` `.scratch/freecal-v1/` to `.scratch/freecal/`. **Ticket numbers don't change.** The five tickets of `.scratch/freecal-v2/` become 324–328, and its `spec.md` becomes `later/ideas.md`.
- Update every reference to the old path (about 220 in 108 files, among them `CLAUDE.md`, the ADRs, `.husky/switched_off_tests.py` with its test, and the `tickets-pdf` skill). **Exception:** `git show design/snapshot-line:.scratch/freecal-v1/...` keeps the old path, as that tag has it.
- Done when the only remaining mentions of `freecal-v1` are those exceptions, this plan and two notes on where tickets 324–328 came from, the pre-commit hook passes, and the ticket overview builds.

### 2. Release documents and ADRs (done 2026-12-31)

- Write `.scratch/freecal/release-0.1.md`: what 0.1 includes, how it departs from `spec.md` (which stays the 1.0 target), and its tickets in working order.
- Write two ADRs: versions and releases; 0.1's simpler Divergence rules. Add the "Not in 0.1" notes. ADR 0025 gets a note that nothing of it is built in 0.1 and that its design is under discussion.
- Add Subscribed Calendar to `GLOSSARY.md`.

### 3. Tickets (done 2026-12-31)

- Every open ticket gets a `**Version:**` line. That line decides; a check before each commit compares it with the list in `release-0.1.md`.
- Write the new tickets from 329 on, none larger than M, and reduce the existing ones (see "Building").
- Correct the blockers. 188 no longer needs 185; its line about dropping moves to 185. 193 no longer needs 313, 18 no longer needs 190, 11 no longer needs 71, 312 no longer needs 306, and 203 no longer needs 200 and 202. 207 needs none of its present blockers except where a reduced version still uses one.
- Give 322 and 323 version 0.2 and link `occurrence-following-discussion.md` from both: its alternative, simpler than ADR 0025, is undecided and comes first.
- Write a triage ticket for feeds with changing Event IDs (0.4) and one for the relaxed Undo rule (0.2).
- Rebuild the overview with `/tickets-pdf`.

### 4. The redesign documents

- `redesign-layout.md`: adapt the parts for the sync tickets to 0.1's rules, or agents will build the merging design. Delete it once those tickets are built.
- `redesign-plan.md`: move the decisions still in force and the switched-off tests to `release-0.1.md`, and point `.husky/switched_off_tests.py` there; delete the rest.
- `docs/agents/redesign-tickets.md` and the skills `implement-redesign` and `code-review-redesign` become the general rules and skills for every ticket.
- `conformance.md` stays. `undo-and-conflicts-decisions.md` and `occurrence-following-discussion.md` move to `later/`.
- `critiques.md`, `critiques-2.md` and `drop-without-roots.md`: check for open points, move those into tickets, then delete.

## Building, in this order

"New" tickets are 329 to 336 (`release-0.1.md`).

### A. Simplify first

1. New: Undo and redo without merging. Delete, don't switch off: the "asks first" dialog and its answers, the comparison inside Undo, the partial Undo.
2. New: a Stale Edit is always refused. Delete the combining of a Stale Edit; add the editor's notice and the drag and delete toast. Keep the check that notices the change, and the comparison (`compare_event`), which 189 needs.
3. 312, reduced: each Undo records the one step it took back. The column `snapshot.undo_over_later_change` goes.
4. New: development and production are separate.
5. 243.

### B. Sync

242, 186, 187, 188, 282, 189, 192, 193, 194, then 201 with 203's "Send" button, 197, 218, and 18 (reduced).

Then a **first try against Posteo and Infomaniak**, each with a test calendar, so that surprises show early.

### C. What the user sees

1. New: the toast and the permanent mark for a change replaced by the server.
2. 207, reduced to viewing. If 0.1 takes too long, this is the first to be postponed, as the mark also shows in the Event's History.

### D. Around it

1. 11, reduced: Backups.
2. New: Subscribed Calendars (probably two tickets: fetching and storing; window).
3. New: one source for the version.
4. 28, reduced to the `.deb`.

### E. Release

1. New: the manual test on Posteo **and** Infomaniak, each with its own test calendar. It covers:
   - creating, editing, moving and deleting, single and recurring, from both sides, and offline;
   - "save, sync, reopen the editor": if the server rewrites the Event and the editor then says "was changed meanwhile", fix that in 0.1;
   - "save, sync, Ctrl+Z": a blocked Undo is accepted in 0.1, only noted for 0.2;
   - importing a Google export into the test calendar. **First** find out, from the code and with an invented Event whose only guest is an address of the user's own, whether importing Events with attendees makes the server send invitations. If it does, settle that before any real export is imported.
2. 63: squash the migrations. From here on, they are fixed (ADR 0008).
3. Tag `v0.1.0`.

## After the tag, by the user

1. Export the calendars from Google.
2. Move the user's own calendars to Posteo or Infomaniak, and the phone with them. Subscribe to those that stay on Google.
3. Mark the calendars read-only in FreeCal for a day or two. Allow writing once everything displays correctly.
4. Use FreeCal daily for a week. What turns up becomes 0.1.1.

## Assumed, confirmed in session 3

- 208 (the dialog choosing server Calendars) and 200 (refused writes wait as if offline) are not in 0.1. Check that today's way of adding server Calendars still works after 194.
