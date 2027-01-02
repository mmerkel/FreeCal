# In 0.1 nothing is merged: the server's version wins, an Undo is blocked and a Stale Edit is refused

Decided with the user on 2026-12-31. ADR 0024 merges every Divergence part by part and asks about each Clash in one dialog. That stays the target, but it takes many tickets before FreeCal can be used at all, and how often Divergences happen in daily use is only guessed. 0.1 therefore has one simple rule for each of the three kinds. Each loses or refuses more than ADR 0024 does, but never silently (ADR 0021).

**A Sync Divergence: the server's version wins.** Where an Event was changed both in FreeCal and on the server since they last agreed, and the two differ, the server's version replaces the user's, also where the two changed different parts. For a Recurring Event (decided 2027-01-01): if its own Event Entry differs, changed on either side, its Excluded Dates included, the server's version replaces it with all its Exceptions; if only Exceptions differ, each is decided on its own, so changes to different Exceptions are both kept, and only one that both changed is replaced; but where one Event Entry would be needed for two Occurrences, a rare case, the whole Recurring Event is replaced (ticket 189). An Event deleted on the server is deleted. It is the Server Event Replacement of ADR 0019 without the Conflict: nothing is left open, nothing waits for the user, and there is no Conflict list, badge or bar. The user learns of it in two ways: a toast that stays until it is dismissed, and a permanent mark on the replaced change in the Calendar History, also shown in the Event's History. The replaced version can be read there but not restored; the user makes the change again by hand. Of an Event deleted on the server, 0.1 shows only that the change was lost: its History can't be opened in the window yet (decided 2027-01-02, ticket 366).

**An Undo or a redo happens only without a Divergence.** Any later change to an Event the step changed blocks it, also a change to another part. A toast says why, and the step stays the next one, so the steps before it can't be reached either. A step over several Events is taken back whole or not at all, so a step partly in a Read-only Calendar or a removed one is blocked too.

**A Stale Edit is always refused.** The editor shows a notice as soon as the change arrives, not only at Save; the draft stays editable and can be selected and copied, only Save is disabled, and Cancel closes the editor. A drag or a delete on a read that is no longer current is refused with a toast, and the drag snaps back.

The rest of the design is the target's: sync compares with the server's Current-Version Marks and finds what each side changed (ADR 0019), an Undo is a Snapshot that names the one it takes back (ADR 0020), and every change is in the Calendar History (ADR 0023). So a later version replaces what happens when a Divergence is found, not how it is found. For each of the three kinds it is decided separately, after some weeks of daily use, whether and how far ADR 0024 is built (planned for 0.3).

Code that combines or asks, built before this decision, is deleted, not switched off. The tag `design/before-0.1` keeps it.

## Considered Options

- **Building ADR 0024 first**: no change is lost where the two sides can be combined, but the first usable version comes much later, and the dialogs are designed without knowing which cases occur.
- **The user's version winning in a sync**: the user's edit stays in view, but it overwrites a colleague's change on the server, where others see it. ADR 0019 rejects it for the same reason.
- **Recording a Conflict and leaving it open**: the user's version could be restored with a click, but it needs the Conflict's tables, its ways to end, a list and a bar.
- **An Undo that skips a blocked step**: older steps stay within reach, but Ctrl+Z would take back an older change while a newer one stays, which the user may not notice.
- **An Undo that takes back the Events it can**: one Event changed by the server wouldn't hold back an import of 50, but half a move or half an import could be left.
- **Saving a Stale Edit over the later change**: the draft isn't lost, but the change made meanwhile is, and nobody is told.

## Consequences

- An edit made offline is lost from the Calendar if anyone changed the same Event meanwhile, even another part of it. The user has to notice the toast or the mark and make the edit again.
- A change to one Occurrence on the server replaces the user's change to the whole Recurring Event, and the other way round. Deleting one Occurrence changes the Recurring Event's Excluded Dates, so it comes back if the server changed any other Occurrence meanwhile. In ADR 0024 an Excluded Date counts for its Occurrence alone.
- An edit made while the previous one is being sent is replaced by the server's own form of that previous edit, if the server rewrites Events after receiving them. This is the rule for a Sync Divergence with what was sent as the base, not a rule of its own; the toast and the mark show it.
- On such a server, every edit is followed by a change from the server, so Ctrl+Z is blocked after each sync. 0.1 accepts this; a relaxed rule is planned for 0.2.
- A move whose other Calendar was removed stays blocked for good, and with it every older step; a step partly in a Read-only Calendar is blocked until the mark is removed. What to do about the permanent block is discussed before a later version builds more of the Undo (ticket 313); ADR 0020 passes over such a move.
- After a blocked step, Ctrl+Z only takes back changes made since. The block ends only if the step can be taken back again or a later version has another rule.
- What the user typed in a refused editor has to be copied by hand.
