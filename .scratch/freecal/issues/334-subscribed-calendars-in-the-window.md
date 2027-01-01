# 334: Subscribed Calendars in the window

**What to build:** The window's part of Subscribed Calendars (333).

- **Adding:** where an Account is added today (`src/lib/AddAccountDialog.svelte`), the user chooses between a CalDAV server and "Subscribe to a calendar", which asks for the address alone. While it is checked the dialog waits; a failure stays in the dialog with the address still there to correct. The field's hint says that the address of a private calendar works like a password. For an `http://` address the dialog warns, without blocking: "This address isn't encrypted. If it is a secret address, use https:// instead."
- **The sidebar** (`src/lib/Sidebar.svelte`) lists Subscribed Calendars in one group "Subscriptions", though each has an Account of its own, below the other Accounts, absent while there are none. A line shows the Calendar's name, its colour, whether it is shown, and its Sync Status, as any Calendar's.
- **Its menu** offers renaming, the colour, "Sync now", "History" once 207 is there, and "Unsubscribe…", which asks first and removes the Account. Not offered: "Manage calendars…", "Mark read-only", importing into it.
- **Its Events** open without Edit and Delete and can't be dragged, as in any Read-only Calendar; the reason says that the Calendar is a subscription. No Calendar select offers it.
- All text in `src/i18n/en.ts`; names and error texts are untrusted text.

Release: `release-0.1.md`, "What 0.1 includes". `GLOSSARY.md`, "Subscribed Calendar".

**Blocked by:** 333

**Status:** ready-for-agent

**Effort:** S

**Version:** 0.1

- [ ] A Subscribed Calendar is added by its address; a failed check stays in the dialog with its reason
- [ ] An `http://` address shows the warning and can still be added; `https://` and `webcal://` show none
- [ ] The group "Subscriptions" lists them all, and only while there are any
- [ ] A failed refresh shows on its line with the last Events still in the grid
- [ ] "Unsubscribe…" asks, then removes it; the menu offers nothing that can't be done
- [ ] No select of a Calendar to write to offers it (editor, import, restore); its Events can't be edited, deleted or dragged
- [ ] Component tests on the fake core; one look in the real window (`run-freecal`) with a feed from a local server

## Comments

- 2026-12-31: written in session 3 of `.scratch/release-0.1-work-plan.md`.
- 2027-01-01, the user: `http://` addresses are fine, but the window warns that for a secret address https is advised. In the text and a box; the warning's wording is proposed, for the user to agree.
- 2027-01-01, the user, on the wording of the warning for `http://`: OK.
