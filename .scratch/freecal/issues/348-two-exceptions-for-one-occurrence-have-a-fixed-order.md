# 348: Of two Exceptions for one Occurrence, the same one always wins

**What to build:** A text can hold two Exceptions for one Occurrence, against RFC 5545 unless they are revisions told apart by `SEQUENCE`. FreeCal keeps the one with the higher `SEQUENCE`, otherwise the first in the text (`latest`, `core/src/event/mod.rs`). A server that only reorders its text so changes the Exception shown, which FreeCal takes for a change on the server: it makes an Incoming Sync Snapshot, and from 189 on can replace a change of the user's to that Occurrence that wasn't sent yet.

- **A fixed order, whatever the place in the text:** the higher `SEQUENCE`, then the newer `LAST-MODIFIED`, otherwise `DTSTAMP`, then a fixed comparison of the contents. Nothing is stored in addition. Strongest con: where the dates are equal too, the choice is stable but arbitrary.
- **The Exception not taken** is named in a Log line, if it isn't yet, without Event content.

Rejected: keeping the one shown so far (two computers can then show different Exceptions of one Calendar); showing both (one Occurrence has one Exception, ADR 0022).

Spec: "Untrusted content". ADRs 0021, 0022.

**Blocked by:** 282

**Status:** needs-triage

**Effort:** S

**Version:** 0.4

- [ ] Two Exceptions for one Occurrence with equal `SEQUENCE`, in either order in the text, give the same Event, for an import and an Incoming Sync
- [ ] A server that only reorders them makes no Snapshot, and an Unsent Change to that Occurrence stays (against Radicale)
- [ ] The one not taken is named in one Log line

## Comments

- 2027-01-01, the user, on decision 2 of ticket 282: this is an issue, to be dealt with in 0.4, unless the check of their Google exports (336) finds any; then whether it moves into 0.1 is decided with the user before the import.
- 2027-01-01, from the review of 282: the next send of the UID writes the Server Object from the Local Store, so it removes the Exception not taken from the server too. To decide at triage whether a Log line is enough for that (ADR 0021: never the answer where data would be lost).
- 2027-01-02, with the user (architecture review before part C): since 361 the choice is made in one place, `SettledUid` (`core/src/event/settled.rs`), for Events and Exceptions, and it already writes the Log line for the version not taken. What is left here is the fixed order among equals and the question of the comment above.
