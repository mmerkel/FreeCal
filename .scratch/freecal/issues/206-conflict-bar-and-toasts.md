# 206: The Conflict bar, and the toasts when the server's version replaces or combines a change or a Conflict ends

**What to build:** A change of the user's that the server's version replaced is never missed (ADR 0019, "Conflicts end at once"), a Server Event Merge is announced once, and so is a Conflict that ends. Old ticket 162 (`git show design/snapshot-line:.scratch/freecal-v1/issues/162-conflict-bar-and-toast.md`) as written, plus old 168's toast (`git show design/snapshot-line:.scratch/freecal-v1/issues/168-server-event-merge.md`), on 198's Signal and 191's answers; changed 2026-12-25 for the Undo and Divergence decisions (`.scratch/freecal/later/undo-and-conflicts-decisions.md`).

- **The Conflict bar** shows while any Calendar has an open Conflict, from the counts in "Sync status changed" (190): “2 changes in “Work” were replaced by the server's”, or for several Calendars how many and the total. "Review" opens the Conflict list for all Calendars (205). It can't be dismissed and goes when the last ends. It reuses 203's bar component; with both bars, the Conflict bar comes first.
- **The Conflict toast** when a Calendar's count rises while the window is shown: “Standup was replaced by the server's version”, or “3 changes in “Work” were replaced by the server's”, with "Review". The window compares with the count it last saw while it runs; nothing is stored, so a count already open at start shows the bar and no toast. With the window closed, the shell's notification is ticket 23's.
- **The merge toast,** once per Incoming Sync whose Signal reports Server Event Merges (198): for one, “Standup was combined with a change on the server: the location” (the Field Groups from 198's Signal) with "Restore previous version" (wording open: 314's Restore Version of the Event's version before that Incoming Sync Snapshot, sent like any change and taken back by Ctrl+Z; with 314's warning for a Recurring Event) and "Open"; for several, “3 Events were combined with changes on the server” with "Show", which opens the Calendar History at that Incoming Sync once 207 exists (until then "Show" is absent). No desktop notification.
- **A Conflict ended by a change of the user's** (191's answer): where the User's Version still had rows not in effect, “The Conflict on “Standup” ended; your version (the title, the location) wasn't kept”, with "History", which opens the Event's History, where Restore Version brings the User's Version back (wording open). A Conflict ended with every row in effect gets no toast.
- **A Conflict an Incoming Sync emptied** ("Conflicts changed" names it, 191): “The Conflict on “Standup” ended: the server now matches your version”, joined to that sync's merge toast where there is one, one toast per Incoming Sync.
- **Conflict Expiry** (ADR 0019, added 2026-12-13): the bar says until when the user's version of the oldest open Conflict is kept ("Your version is kept until 12 March"), from 190's list; a toast when the drop ends Conflicts (190's Signal): "2 Conflicts were closed with the server's version (older than 90 days)", naming the Event where it is one.
- **Toasts' rules** (spec: "Toasts"); the bar and the toasts are announced to screen readers once, not on every change of a count. Names of Calendars and Events are untrusted text.

Spec: US-71, US-73, US-153; the Conflict bar under the frontend; "Toasts"; "Signals"; "Untrusted content". ADR 0019 ("Conflicts end at once", "How a Conflict ends", "A Server Event Merge"), 0024 ("Automatic merge, always"). Layout: "By phase", "P5 and P6".

**Blocked by:** 191, 198, 205, 314

**Status:** ready-for-agent

**Effort:** S

**Version:** 0.3

- [ ] The bar shows while any Calendar has an open Conflict, with the texts for one and several Calendars, goes with the last, and can't be dismissed
- [ ] "Review" opens the Conflict list
- [ ] A toast with "Review" when a count rises while the window is shown; none at start
- [ ] A toast after an Incoming Sync with Server Event Merges: "Restore previous version" and "Open" for one, naming the Field Groups combined; a count for several
- [ ] A toast when a change of the user's ends a Conflict whose version wasn't kept, naming the Field Groups, with "History"; none when every row was in effect
- [ ] A toast when an Incoming Sync ends a Conflict, joined to its merge toast
- [ ] The bar says until when the user's version is kept; a toast when Conflicts expire
- [ ] Announced to screen readers once
- [ ] Component tests on the fake core for each rule

## Comments

- 2026-12-13 (with the user): no reminder before a Conflict expires for now, only the bar's date and the toast after it. Proposed and set aside until users show they need it: one desktop notification per Calendar 7 days before its oldest open Conflict expires, recorded once on the Conflict so it is neither repeated nor missed.
- 2026-12-25, rewritten for the Undo and Divergence decisions (batch D7 of `.scratch/freecal/later/undo-and-conflicts-decisions.md`): the merge toast's "Undo" (an Undo limited to the Event) gives way to Restore Version of the version before; the toasts of a Conflict ended by a change of the user's and by an Incoming Sync are added, replacing the chip's badge as the only notice. Inferred in D7, for review: the merge toast names the Field Groups combined; the ended-Conflict toast's button reads "History".
- 2026-12-31 (session 3 of the 0.1 plan): the bar component this reuses is built by 339, no longer by 203. Whichever of the two is built first makes it.
