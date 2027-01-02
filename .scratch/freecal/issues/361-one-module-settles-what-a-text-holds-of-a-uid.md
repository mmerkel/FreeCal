# 361: One module settles what a file or a server holds of a UID

**What to build:** An iCalendar text can hold several versions of one Event under one UID, Exceptions in another form than their Event gives them, or Exceptions beside an Event that doesn't repeat. What FreeCal makes of them is decided in several places, which disagree. One module, **`SettledUid`** (`core/src/event/settled.rs`), takes all Events of a UID side by side and gives back finished Entry Version Contents, and what it left out.

Two bugs, both tried in the review:

- **An import keeps the older version.** Of two versions of an Event that isn't an Exception, it keeps the first in the file (`assemble`, `core/src/import/mod.rs`), not the one with the higher `SEQUENCE`, and doesn't count the other as left out (ADR 0021).
- **A sync gives Exceptions the wrong form.** It keeps the version with the highest `SEQUENCE` but takes the form of the recurrence IDs from the first one (`contents_of_uid`, `core/src/event/mod.rs`; likewise `conform_recurrence_ids`, `core/src/ical/read/mod.rs`). An all-day version kept beside an Exception with a time breaks ADR 0022 and the Store Check's `RECURRENCE_ID_FORM`. In the review such a Calendar stayed empty after a sync with Radicale; the cause wasn't looked for, so start there.

The rules:

- **Which version:** the highest `SEQUENCE`, the first of equals, for Events and Exceptions alike, from a file, a feed or a server.
- **The form of the recurrence IDs** comes from the version kept. Which Event gives it is one function, `recurring_schedule` (`core/src/event/recurrence_id.rs`): all Events of a UID on one side in, the Event Schedule of the one that isn't an Exception out, none when it doesn't repeat or isn't there (ADR 0022). The reader and this module use it; the other places follow in 263, where they first matter.
- **Exceptions beside an Event that doesn't repeat** become single Events with UIDs of their own, as the import does today, also for a feed (333). CalDAV keeps ignoring such a resource until 263.
- **What was left out** is told: the import counts it, in a text that fits both cases, e.g. "1 event left out: the file has another version of it."; a sync writes a Log line naming the UID and nothing of the Event's content.
- **An import into a Calendar that has the UID** passes the stored Event's schedule, used only where the file has Exceptions without their Event. Pairing with stored Events stays in `Loaded::pair`.
- **`ImportedEvent`** moves to `core/src/ical/read/` and loses its `exceptions`: the reader gives the Events of a UID flat. Types of their own for Exceptions are 265. `all_floating`, filled and never read, goes.

Spec: "Untrusted content"; "Recurrence". ADRs 0021, 0022.

**Blocked by:** none

**Status:** ready-for-agent

**Effort:** M

**Version:** 0.1

- [ ] A file with two versions of an Event under one UID, the older first, imports the newer and counts one left out (test through the core interface, written first and failing); the same with the newer first
- [ ] A Server Object whose kept version is all-day beside an older one with times, and an Exception: the Exception has the form of the kept version, the Calendar shows the Events, and the Store Check passes (against Radicale, written first and failing)
- [ ] A sync that leaves a version out writes one Log line with the UID, and nothing of the content
- [ ] `import::run` and `assemble`, the CalDAV Incoming Sync, `ical/roundtrip.rs` and the writer's tests all go through `SettledUid`; `contents_of_uid`, `latest_in_form` and `latest` are gone as functions of their own
- [ ] `recurring_schedule` replaces the reader's `recurring_start`
- [ ] The rules are tested once, on `SettledUid`; repeated cases in the import's and the sync's tests go, one each stays to prove the connection

## Comments

- 2027-01-02, with the user: from the architecture review before part C (`/improve-codebase-architecture`, grilled candidate by candidate).
- 2027-01-02: the user approved `SettledUid` and `recurring_schedule` (code only). Until 263 the writer, `Loaded`, the Undo, the matching, the plan and the Store Check take the form from an Event that doesn't repeat too; no stored UID has Exceptions beside one until then.
