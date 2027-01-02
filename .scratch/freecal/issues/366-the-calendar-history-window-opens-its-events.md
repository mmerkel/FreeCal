# 366: The Calendar History window lists a line's Events and opens their Histories

**What to build:** What was left out of 207 and 332 for 0.1 (the user, 2027-01-02). Window and a paged read of the core; still to view only.

- **A line with several Events opens to list them,** those whose change by the user was replaced first and marked, 50 at a time with "Show more", as an import or a First Sync can have thousands.
- **An Event's History opens inside the Calendar History window,** with "Back", in the same form for an Event that is gone: the core already reads a deleted Event's History (`Core::event_history`). Until then, what the user changed in an Event the server deleted can't be read in the window.
- **"Show" in the toast for replaced changes** (332) opens the window at the newest sync that replaced one. It doesn't dismiss the toast.
- **To decide at the triage:** whether the filter "Only my changes" is needed (everything but syncs). The user wasn't sure, and it would hide the syncs that replaced a change of theirs.

**Strongest con:** the Event itself can't be reached from its History there; the user finds it in the grid.

Spec: US-83; "Calendar History"; "Untrusted content". ADRs 0027, 0023.

**Blocked by:** 207, 332

**Status:** needs-triage

**Effort:** M

**Version:** 0.4

- [ ] The core lists the Events of one Snapshot in pages, replaced ones first, gone ones included
- [ ] A line with several Events opens to its list; each Event named in the window opens its History there, with "Back"
- [ ] The toast's "Show" opens the window at the newest sync that replaced a change
- [ ] Core tests through the interface; component tests on the fake core

## Comments

- 2027-01-02: written from the user's answers before part C. The user said "maybe 0.4" for the Version.
