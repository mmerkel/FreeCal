# 347: The Store Check runs in the first release

**What to build:** The `.deb` of 0.1 that the user uses daily for a week runs the Store Check as debug builds do: before each Database Transaction that wrote the Calendar History commits (`DatabaseTransaction::commit`, `core/src/store/mod.rs`). The user's real Events hold combinations no test has, and from 188 on the server's Current-Version Marks, which the Store Check covers, decide what an Incoming Sync replaces (189) and an Outgoing Sync sends (192).

- **Measure first,** in a release build, on a Local Store of a realistic size (years of Events, recurring ones with Exceptions, one CalDAV Calendar): one edit, and one Incoming Sync, with and without the Store Check. It reads the whole Local Store and writes every UID as iCalendar each time.
- **If an edit gets noticeably slower,** the queries that are cheap stay at each commit, and the whole Store Check runs once at startup. Which limit counts as noticeable is a decision for review, with the figures.
- **A build option** switches it on, for this package only: off by default, so that a normal release build still doesn't run it. The documented command that builds the package (28) names it. Strongest con: the package the user tests isn't built exactly like later ones.
- **On a violation FreeCal stops,** as on a Local Store Malfunction (ADR 0021): the Database Transaction is rolled back, nothing of it is sent, and the Log names the rule and the rows, never Event content. Strongest con: where an Incoming Sync causes it, FreeCal stops again at every start, until a fix, or until the Local Store is deleted and synced again, which loses the Unsent Changes. The alternative, only a Log line, would store the fault and perhaps send it.
- **The documents:** `CODING_STANDARDS.md` ("runs in debug builds only"), the head of `core/src/store/check.rs`, and ADR 0023, whose rejected option "The Store Check in use" rests on its queries never deciding what is sent, name this exception and its reason.

It doesn't find everything: a server's mark on an Entry Version never sent passes where its Unsent Change is missing too (188, decision 1).

ADRs 0021, 0023, 0026.

**Blocked by:** 28, 192

**Status:** ready-for-agent

**Effort:** S

**Version:** 0.1

- [ ] The figures of an edit and an Incoming Sync, with and without the Store Check, are in a comment here, with the size of the Local Store
- [ ] A release build with the option refuses a commit that breaks an invariant: nothing is stored and FreeCal stops, with a Log line naming the rule and the rows; a test covers it
- [ ] A release build without the option doesn't run the Store Check
- [ ] The documented command builds the `.deb` of 0.1 with the option, and the steps of a release say that it goes after the week of daily use
- [ ] The steps for the user after a violation are written down: where the Log is, and what deleting the Local Store loses
- [ ] `CODING_STANDARDS.md`, `check.rs` and ADR 0023 name the exception

## Comments

- 2027-01-01: written with the user during the run of part B, after the review of 188. The user agreed to the Store Check in the release build for the week of daily use, and to stopping on a violation rather than only logging it.
