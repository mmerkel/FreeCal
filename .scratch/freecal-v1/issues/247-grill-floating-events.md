# 247: Grilling: Events without a time zone stay floating

**What to build:** decisions for tickets 248 to 251, in a grilling session with the user (/grilling), held after the redesign. From the discussion of ticket 246 (with the user, 2026-12-02).

The direction, agreed with the user: an Event that arrives without a time zone (RFC 5545, 3.3.5, "floating") is kept so, instead of being pinned to a zone as ADR 0007 has it. It then takes place at its wall time in whatever the Display Time Zone is. A setting of each Calendar says whether its floating Events are pinned: no, or yes, to a chosen zone. It is meant for Calendars whose program leaves the zone out by mistake, so that a match in Berlin at 15:00 would show at 15:00 in New York too.

Terms: **Floating Event** (glossary), an Event whose times have no time zone; **Calendar's Pinning Zone** (glossary), the zone a Calendar's setting gives its Floating Events. "Pinned Zone" changes its meaning or goes.

Questions for the grilling, each with a recommendation to start from:

- **Where the setting applies.** When Events are read, as pinning does today, or when their instants are worked out, with the Event stored floating either way. Recommended: the second. Changing the setting then rewrites no Event, can be taken back, makes no Snapshot and sends nothing, and recurrence IDs stay floating whatever the setting. Strongest con: an Event's instants then depend on its Calendar, so every place that works them out needs the Calendar's setting, and moving an Event to another Calendar can change when it takes place.
- **The default.** Recommended: not pinned, for every Calendar, as the RFC says. Strongest con: Events floating by mistake show the wrong time once the user travels, until the user finds the setting. Whether a CalDAV Calendar's `calendar-timezone` (RFC 4791) is the default, or only the zone offered first when the user turns pinning on.
- **Local Calendars and imports.** Whether the import preview offers "use <zone> for these", and whether that sets the Calendar's setting, which also covers the Events it already holds, or writes the zone into the imported Events only. Whether Local Calendars have the setting at all.
- **Times in a zone FreeCal can't map** to an IANA zone. They have a zone, so floating would be wrong. Recommended: they stay pinned as today, with their mark and note. Strongest con: most of the pinning code stays for them. The alternative is to work out their times from the text's `VTIMEZONE`, a ticket of its own.
- **One floating end.** RFC 5545 doesn't allow it. Recommended: it takes the zone of the other end, as today (ADR 0007, rule 3).
- **Editing.** Whether a drag, a resize or a new time keeps a Floating Event floating (recommended: yes), also in a Calendar that pins, and whether the editor offers "No time zone" for any Event or only keeps it for one that has none.
- **Moving and copying** to a Calendar with another setting: whether the wall time or the instant is kept. To Google: its API is believed to need a zone or an offset for timed Events (to check), so a zone has to be chosen; ticket 24 writes the Pinned Zone there today.
- **The Event Comparison.** Whether one side floating and the other zoned, at the same wall time, is a change of the time (recommended: yes), and what an import with "update existing" does then.
- **What follows the Display Time Zone.** Reminders of Floating Events (ticket 12), and the day an Event falls on, when the zone changes while FreeCal runs.
- **What the user sees:** the details' note for a Floating Event, and the wording and place of the setting (the Calendar's ⋮ menu). It is never sent to the server, so a read-only Calendar can have it.

Spec: US-50 to US-54; "Out of Scope". ADRs 0007, 0012.

**Blocked by:** 195, 197, 203, 206, 207, 209, 214, 217, 246

**Status:** ready-for-human

**Effort:** S

- [ ] Grilling session with the user; decisions recorded in tickets 248 to 251
- [ ] ADR 0007 amended, with its rejected option "Floating times as a third kind"; the spec has a user story for the setting and its passages on floating times; `GLOSSARY.md` has the agreed terms
- [ ] Tickets 248 to 251 are reworded, split or re-sized from the decisions and set to `ready-for-agent`

## Comments

- 2026-12-02 (with the user): written with 248 to 251, which are drafts until this grilling. The setting per Calendar is the user's proposal. Where it applies, and every recommendation above, is not decided yet. The whole is meant to be done before the first release, as there are no Local Stores to migrate until then (ticket 63).
- 2026-12-03 (with the user): the terms Floating Event and Calendar's Pinning Zone approved, both glossary. `GLOSSARY.md` has them, marked as planned; the grilling settles the entries of Event Time Zone and Pinned Zone.
