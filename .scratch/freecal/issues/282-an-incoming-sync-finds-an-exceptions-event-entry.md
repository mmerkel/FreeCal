# 282: An Incoming Sync finds an Exception's Event Entry

**What to build:** ADR 0019, "Which Event Entry an incoming Exception is": a server names an Exception only by its recurrence ID, so an Incoming Sync has to find the Event Entry it is. A pure function (`sync/matching.rs`) over the UID's versions with the server's mark, its current versions and the incoming ones; 189's Incoming Sync Plan calls it. The first that applies:

1. The user's current Exception of the Occurrence, where its content equals the incoming one.
2. The Event Entry whose version with the server's mark names the Occurrence, even if the user deleted it.
3. The user's current Exception of the Occurrence.
4. A new Event Entry.

- **A changed form:** where the incoming Recurring Event has another zone or kind, the recurrence IDs of the versions with the server's mark are put into its form for this comparison only (ADR 0022), and the user's current ones too. If two then name one Occurrence, the one that named an Occurrence of the rule before goes first, then the older Event Entry.
- **No incoming Exception and no Event Entry is matched twice.**
- **Until 189** the Incoming Sync uses it in place of 277's simpler rule wherever it writes an Exception.

ADRs 0019, 0022, 0023. Layout: "By ticket", 282.

**Blocked by:** 188, 277

**Status:** done

**Effort:** M

**Version:** 0.1

- [x] Each of the four steps has a unit test, and so has each pair of steps that could both apply
- [x] Deleted here and changed on the server: one Event Entry
- [x] Deleted and made again here: unchanged on the server, changed on it, and equal to the second after a send whose answer was lost
- [x] Deleted on both sides, then back on the server: a new Event Entry
- [x] A series the server made all-day, with two Exceptions on one day: the rule's choice, whatever the order they come in
- [x] Through the core interface against Radicale: an Exception changed on the server keeps its ID, also when its Recurring Event changed zone

## Comments

- 2026-12-15 (with the user): from the discussion of 277. The user's rule: a creation is a creation, a deletion a deletion; only an Incoming Sync looks for an identity, by the server's version.
- 2026-12-15 (with the user): approved, code only: the module `sync/matching.rs`.
- 2027-01-01 (build): Started from commit 6312cff.
- 2027-01-01 (build): Built: `match_exceptions` (`sync/matching.rs`) tells which Event Entry each incoming Exception of a UID is, by ADR 0019's four steps, and today's Incoming Sync writes by it. So an Exception the user deleted and the server changed goes on in its Event Entry. Tests: each step, each pair of steps, a changed zone and the series made all-day as unit tests, every list asked in both orders; against Radicale, an Exception changed on the server, then with its Recurring Event in another zone, and the series made all-day (`core/tests/caldav_sync.rs`), and deleted here, then on both sides (`core/tests/server_mark.rs`). "Deleted and made again here" is tested as unit tests only.
  1. **Decision, for review:** where two incoming Exceptions could be one Event Entry (its version with the server's mark names one Occurrence, the user's current one another), the earlier step wins: each step is asked for every incoming Exception before the next. Alternative: each Exception through all its steps, in the order of the Occurrences. Strongest con: the Exception that loses may become a new Event Entry although the server's mark was for its Occurrence, which splits its History.
  2. **Decision, for review:** which content is taken where the server's own text has two Exceptions for one Occurrence stays as before: the highest `SEQUENCE`, then the first in the text. The matching gets one per Occurrence, so the order decides the content there, and the Event Entry only through step 1 (corrected in the review). Alternative: a fixed order of the contents. Strongest con: a server that only reorders its text changes the Exception shown.
  - **Builds on:** 188, decision 1 (which UIDs have marks) and decision 2 (after an Incoming Sync the marks are on the current versions).
  - **Near misses:** none.
  - **Layout plan:** departed from, and amended at "282": `propagate_to_events` went from `event/` already and is `propagate` in `sync/caldav/incoming.rs` until 189.
  - **New terms** (code only): `match_exceptions`, `versions_with_server_mark`, `contents_of_uid`, `latest_in_form` (new terms).
  - **Switched-off tests:** none. **Conformance Breaches:** none added or ended.
- 2027-01-01: Review of 6312cff..d774ab8. No wrong match was found in the four steps.
  - **Fixed, tests:** "Deleted and made again here" needed a test against Radicale, as the unit tests compare contents made in the test, not what FreeCal sent and read back. Two new ones in `core/tests/server_mark.rs`: unchanged and changed on the server (the first's Event Entry goes on), and a send whose answer was lost (the second stays, and the server's mark moves to it). The latter fails without step 1. The test proxy can now lose the answer of a write.
  - **Fixed, tests:** box 5's "whatever the order they come in" had only one incoming Exception; now also two for that day, in both orders.
  - **Fixed, decision 2's wording:** the order of the server's text can decide the Event Entry too, through step 1, where the one taken equals an Exception of the user's. That is the ADR's order of steps.
  - **Fixed, comments:** the heads of `event/mod.rs` and `sync/mod.rs`, `conforming_first_wins` (also serves the user's change of timing), `versions_with_server_mark`, `current_version_of_sql`; the sentence of `CODING_STANDARDS.md` on what every Provider shares names `sync/matching.rs`. Names in `propagate` and `by_occurrence` made clearer.
  - **Fixed, ticket 189:** its "What comes out" named the function that went, and `Loaded::pair`, which the import keeps. A comment there says what the plan has to do after a change of zone or kind.
  - **Declined:** a cancelled Occurrence counts as none of the rule's in the choice between two on one day, as for the Occurrence Kind; now said in the comment. Con: an Exception beside an Excluded Date for it loses to an older one that names no Occurrence at all.
  - **Declined:** a deleted Exception that comes back stays an Unsent Change, so its UID is sent once more as the server has it: glue, ended by 189. Con: until then it shows as unsent.
  - **Declined:** that `by_occurrence` repeats the lookup of `Loaded::slots_of`, that the Event that isn't an Exception is looked for in three places, and that two lists are put into tuples for the call: three types, each one line, and 189 replaces `propagate`. Con: three places to change together.
  - **Declined:** the names `Stored` and `contents_of_uid`. Con: `Stored` is also used for the server's side.
  - **Deleted here, changed on the server,** against the user's decision of 2027-01-01 (189, ADR 0027): the server's version comes back in the same Event Entry, and the deletion stays readable in its History. Deleting an Occurrence adds an Excluded Date, so the whole UID is the server's, as decided. Two gaps until later tickets: today's Incoming Sync takes the whole UID also where only Exceptions differ (189), and the user isn't told that the deletion was replaced (332). Both are in 0.1. 282 gives 189 what it needs for either outcome.
  - **Decision 1, still for review,** unchanged. On approval ADR 0019 is amended: each step is asked for every incoming Exception before the next, no Event Entry is matched twice, and the user's current versions are put into the incoming form too, as this ticket asks.
  - **Decision 2:** unchanged but for its wording; ticket 348 records the user's answer and takes it up.
  - `Near miss:` decision 1, 189; the run goes on, as another order changes only `match_exceptions` and its tests. Decision 2: none, no later ticket builds on it.
  - **New terms** (code only), for approval: `match_exceptions`, `versions_with_server_mark`, `contents_of_uid`, `latest_in_form`, and, not listed by the build, `Stored`, `by_occurrence`, `holds`, `not_exception` (`sync/matching.rs`).
  - **Follow-up ticket:** none new. Of two Exceptions for one Occurrence from the server, the one not taken is dropped silently, and the next send of the UID removes it from the server too; older than this ticket. Ticket 348, written during this review, covers the choice and a Log line; the loss by the next send is now a comment there.
  - **Switched-off tests:** none. **Conformance Breaches:** none added or ended.
- 2027-01-01, the user, on decision 1: approved, with the new terms; ADR 0019 is amended. Decision 2 is ticket 348.
