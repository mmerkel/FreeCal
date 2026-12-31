# 246: A side without its Recurring Event is compared against another side's

**What to build:** from the discussion of ticket 237's decision 2 (with the user, 2026-12-02). The Event Comparison gives each of its three sides' Exceptions their Occurrence Keys against that side's own Recurring Event (`occurrence_keys`, `core/src/comparison/mod.rs`). A side without one uses the recurrence ID as obtained. So an Exception that didn't change can have two keys: `2026-10-06T10:00:00` on the side with the Recurring Event, `2026-10-06T10:00:00[Europe/Berlin]` on the side without. The comparison then sees one Exception deleted and another created.

Seen on 67feb84: import an Exception alone, with a recurrence ID in a zone, import its Recurring Event, then undo the second import. The Undo ends the Exception's Event Version and begins an identical one, a change to an Event nobody changed. With an all-day recurrence ID, whose text is the same either way, it leaves the Exception alone, as it should. No data is lost in either case.

- **One Recurring Event is lent:** a side that has no Recurring Event takes its Occurrence Keys against one that another side has: that of the current versions (`ours`), otherwise of `base`, otherwise of `theirs`. A side with its own keeps using its own, as moving a Recurring Event's time moves its Exceptions' recurrence IDs (ADR 0012). With no Recurring Event on any side, the keys are those without one (next rule). The CalDAV sender's pairing already lends in this way (`Loaded::pair_with_server`, `core/src/event/mod.rs`).
- **Without a Recurring Event, a time with a zone counts by its instant:** today it counts as obtained, so one Occurrence named in two zones is two. Seen on 05abd6f: import an Exception alone with `RECURRENCE-ID;TZID=Europe/Berlin:20261006T100000`, then an updated one with `RECURRENCE-ID:20261006T080000Z` (or `;TZID=America/New_York:20261006T040000`) and "update existing". The preview counts it as existing, but the Calendar then shows both the outdated and the updated one. The Occurrence Key without a Recurring Event (`RecurrenceId::occurrence_key`) becomes the instant, written in UTC in a form `RecurrenceId::read` reads back, as the window gets it as the Exception's recurrence ID and sends it back. A date and a time without a zone stay as obtained: RFC 5545 (3.8.4.4) allows them only beside an all-day or a floating start, so they need no zone to compare by. A time without a zone is not pinned while its Exception is alone: the Recurring Event may be pinned to another zone later, and the writer would send a zone the server's Recurring Event doesn't have. The Local Store keeps every recurrence ID as obtained; the instant exists only in memory.
- **Never two under one key:** Exceptions stored alone may have recurrence IDs that are two without a Recurring Event and one against it: a date beside a time, or a time without a zone beside one with a zone (both break RFC 5545, but imported and synced data is untrusted), or the two instants of the hour repeated when the clocks go back. Against a lent one they would get one key, which `UidVersions::new` refuses and the Undo takes for a Local Store Malfunction (`side`, `core/src/history/undo.rs`), stopping FreeCal over valid data. A side where that happens keeps its keys as obtained, all of them. Two versions for one Occurrence against the side's own Recurring Event stay refused.
- **The callers' keys are the comparison's:** the Undo makes the keys a second time to pair the outcome with its Event Versions (`side`, `keys_of`), so both must come from the same lending; best is one function that gives both. Where the Undo looks for the later changes (`later_changes`), it compares several states of the UID one after the other and looks their Occurrences up in one map, so all of them use one lent Recurring Event.

Strongest con, accepted: the compiler still doesn't stop a future caller from comparing a key made with a Recurring Event with one made without. An enum for the Occurrence Key wouldn't either, and would stop all-day Exceptions from matching or need an equality written by hand.

Spec: "Undo". ADR 0012; ADR 0019; ADR 0020. Layout: "By phase", P3, 246.

**Blocked by:** 237

**Status:** wontfix

**Effort:** S

- [ ] Undoing the import of a Recurring Event whose Exception was stored alone leaves the Exception's Event Version as it is, for a recurrence ID in the Event Time Zone, in another zone, and all-day (test through the core interface, written first and failing for the zoned ones)
- [ ] Importing an Exception alone, then an updated one that names the same instant in UTC or in another zone, with "update existing", leaves only the updated one (test through the core interface, written first and failing)
- [ ] Without a Recurring Event, a date, a time without a zone and a time with a zone are three different Occurrences, and an Exception whose recurrence ID the window got in UTC can be changed and deleted
- [ ] The comparison's own tests cover a lent Recurring Event from each side, and the order `ours`, `base`, `theirs` where two differ in their zone
- [ ] An Undo to a state with two Exceptions alone that a lent Recurring Event would make one Occurrence (a date and a time) brings both back and doesn't stop FreeCal
- [ ] The later changes of an Undo are found when the Recurring Event arrived or went between the Snapshots compared
- [ ] The doc comments of `UidVersions` and `occurrence_keys` say whose Recurring Event the keys are against
- [ ] `GLOSSARY.md`, Occurrence Key (wording approved): "What the recurrence IDs of one UID are compared by: the Normal Form against their Recurring Event, or, without one, the instant of a time with a zone, and otherwise the recurrence ID as obtained."
- [ ] ADR 0012 has the rule and its RFC reason, with an amendment, and its rejected option "A UTC form independent of the Recurring Event" says why this isn't it: it is never stored, so new time zone rules change nothing stored, and dates and times without a zone keep their own form

## Comments

- 2026-12-02 (with the user): written `ready-for-agent`, run before 189, the comparison's next caller. The rule "Never two under one key" was added while writing it, after the discussion.
- 2026-12-02 (with the user): the rule "Without a Recurring Event, a time with a zone counts by its instant" added, with its boxes. It amends ticket 88's decision that a lone recurrence ID counts as obtained. Strongest con, accepted: the ticket has two outcomes, as both change how the same keys are made. Two lone Exceptions stored in different zones could become one Occurrence through new time zone rules, a Local Store Malfunction; accepted as very rare, and the Normal Form has the same risk.
- 2026-12-03 (with the user): the term Lent Recurring Event approved, code only: another side's Recurring Event, against which a side of the Event Comparison without one takes its Occurrence Keys.
- 2026-12-03 (with the user): replaced by 256. With one stored form there are no keys to lend a Recurring Event for (ADR 0022); the two faults seen here are boxes there.
