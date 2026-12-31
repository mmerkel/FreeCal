# 282: An Incoming Sync finds an Exception's Event Entry

**What to build:** ADR 0019, "Which Event Entry an incoming Exception is": a server names an Exception only by its recurrence ID, so an Incoming Sync has to find the Event Entry it is. A pure function (`sync/matching.rs`) over the UID's versions with the server's mark, its current versions and the incoming ones; 189's Incoming Sync Plan calls it. The first that applies:

1. The user's current Exception of the Occurrence, where its content equals the incoming one.
2. The Event Entry whose version with the server's mark names the Occurrence, even if the user deleted it.
3. The user's current Exception of the Occurrence.
4. A new Event Entry.

- **A changed form:** where the incoming Recurring Event has another zone or kind, the recurrence IDs of the versions with the server's mark are put into its form for this comparison only (ADR 0022), and the user's current ones too. If two then name one Occurrence, the one that named an Occurrence of the rule before goes first, then the older Event Entry.
- **No incoming Exception and no Event Entry is matched twice.**
- **Until 189** the Incoming Sync uses it in place of 277's simpler rule wherever it writes an Exception.

ADRs 0019, 0022, 0023. Layout: "By phase", P3, 282.

**Blocked by:** 188, 277

**Status:** ready-for-agent

**Effort:** M

**Version:** 0.1

- [ ] Each of the four steps has a unit test, and so has each pair of steps that could both apply
- [ ] Deleted here and changed on the server: one Event Entry
- [ ] Deleted and made again here: unchanged on the server, changed on it, and equal to the second after a send whose answer was lost
- [ ] Deleted on both sides, then back on the server: a new Event Entry
- [ ] A series the server made all-day, with two Exceptions on one day: the rule's choice, whatever the order they come in
- [ ] Through the core interface against Radicale: an Exception changed on the server keeps its ID, also when its Recurring Event changed zone

## Comments

- 2026-12-15 (with the user): from the discussion of 277. The user's rule: a creation is a creation, a deletion a deletion; only an Incoming Sync looks for an identity, by the server's version.
- 2026-12-15 (with the user): approved, code only: the module `sync/matching.rs`.
