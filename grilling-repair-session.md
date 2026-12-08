# Grilling session: repairing broken server shapes, and the server's form after a write

Handoff for a later session. Started 2026-12-06 on the branch `explore/unknown-fields-and-change-journal`. Run as `/grill-with-docs`, "before writing anything down". **Nothing has been written into ADRs or tickets yet.** The user's rule: write only once the grilling ends and the user confirms that both sides understand the design the same way.

## State

- Uncommitted edits so far (written before the grilling started):
  - comments on tickets 73 and 74 (`.scratch/freecal-v1/issues/`);
  - the glossary term **Pending Repair** (`GLOSSARY.md`, Internals).
- Rounds Q1–Q19 are answered (below).
- 2026-12-08: the user split the topics and took the ticket 193 part first. Q23–Q28 on it are answered (below).
- 2026-12-08: the ticket 193 part is **written** (uncommitted): ADRs 0017 (reader drops `SCHEDULE-STATUS`), 0018 (line 24 exception gone), 0019 ("An Outgoing Sync", the old option, consequences); ticket 193 rewritten with a comment; comments on 189, 213, 74, 126; `redesign-plan.md` and `redesign-layout.md`. Q30 (agreed): Google's `created` and `updated` are dropped and leave ADR 0017's neutral-name candidates; written into ADR 0017 and ticket 210 (drop list, comment with the two Q15 checks on RRULE text and `sequence`). The other Q15 checks and Q16 belong to the repair part.
- **Open:** Q20–Q22, which came out of the final pros/cons review. Ask the user for answers to them. Then confirm the shared understanding, and write only after the user agrees.

## The question we started from

Can `event_version` (the user's line of the Calendar History) hold more invariants if the Sync Engine takes over some edge cases? The cases:
- (a) a single Event plus an Exception with the same UID;
- (b) an Exception that names no computed Occurrence;
- (c) a Server Event Merge, with its Zero-length Event Versions;
- (d) a lone Exception.

## Decisions made before the grilling

- **Repair at read.** The reader repairs (a) and (b) the same way every time, with the import's split step. That step is `ImportedEvent::single_beside` in `core/src/import/mod.rs:164`; the v5 UUID comes from `split_uid` in `core/src/event/mod.rs:1006`. The server-marked versions hold the repaired form, so `event_version` holds no broken form.
- **Pending Repair.** A Provider-specific record of repairs the server still lacks; the term is approved and in the glossary. Repairs are sent proactively (Q21 may change this for (b)). The original is rewritten first with `If-Match`, then the derived resources are created with `If-None-Match: *`.
- **Meetings.** Sent anyway for now; the attendee features ticket (126) revisits this.
- **ADR 0022.** The Ignored Resource kind for (a) goes. Its "FreeCal never writes to a server to repair" is reversed for (a) and (b).
- **Tickets 73/74.** The repair doesn't wait for them.
- **Storage stays as planned.** Keep `server_mark` on `event_version` (ticket 188) rather than a table of server versions, in either form:
  - (i) all server versions in a new table;
  - (ii) the server versions as the union of the marked rows and a new table.

  The user dislikes the copies. (ii) was judged worst. Both become Considered Options.
- **Ticket 193.** The server's form of FreeCal's own write is an Incoming Sync change: an Incoming Sync Snapshot through ticket 189's plan and writer. The read-back stays, for the ETag. There is no in-place replacement any more, which removes the exception in ADR 0018 (line 24).

## Answers in the grilling (Q1–Q19)

1. **Earlier rejection reversed.** ADR 0019 rejected this option at line 80, giving two cons: the Undo of the user's last change is refused, and a write leaves two history entries. Both cons are accepted, with no special-casing in Undo.
2. **SEQUENCE.** Ticket 126 owns it. Until then, FreeCal keeps a server's SEQUENCE among the Unimplemented Fields and writes it back unchanged (ticket 176). Google refuses a lower `sequence`, but a bump on the server arrives as an Incoming Sync change, so FreeCal holds the latest. **Note for ticket 126:** since ticket 193's change, a SEQUENCE bump on the server becomes an Incoming Sync Snapshot after a write; Google refuses lower values.
3. **CalDAV reader.** Drops the `SCHEDULE-STATUS` parameter (RFC 6638). CREATED stays as it is (`once`). This becomes a note on the CalDAV reader ticket.
4. **One form for the Repeat Rule** (fixed part order, one UNTIL form). Agreed, but it does **not** block ticket 193: without it, the cost is only extra entries if a server reorders. It goes as a **comment on ticket 74**, whose module already sorts the rules.
5. **Unreadable rule.** No repair. All Exceptions stay with the Recurring Event. The invariant reads "every Exception names an Occurrence, unless its rule is unreadable".
6. **One split function** for both the import and sync. The import gains the (b) repair; today it repairs only (a) (`assemble`, `import/mod.rs:317`).
7. **Two Exceptions for one Occurrence** (after the one form). The latest stays; the other is split off as an Event of its own.
8. **Excluded Date and RANGE.**
   - An Exception on an Excluded Date counts as (b).
   - `RANGE=THISANDFUTURE` needs nothing special. Ticket 75 implements it later. Until then it sits in the Unimplemented Fields as an unknown parameter of the recurrence ID, read as "no range".
   - **One test in 263:** when an off-rule Exception with a range is split off, the parameter's tree entry goes with its RECURRENCE-ID.
9. **Write order.** As above. A 412 at either step deletes the record and reads the resource again.
10. **Another FreeCal got there first.** A failing `If-Match`, or an existing resource with the derived UID, means "already done": drop the record and read again.
11. **Guard and visibility.** Repairs count in the Mass-Change Guard. They show as Unsent Changes, plus a Log line per repair naming the href.
12. **(c) and (d) stay.** (c) keeps its Zero-length Event Versions; (d) stays a legitimate shape.
13. **Google.** The repair step is Provider-neutral. The Pending Repair and the sending exist for CalDAV only. **Note for ticket 210:** if (b) is seen on Google, sending its repair means cancelling the instance and creating an Event. The con is accepted: if the user edits a split-off Event, Google holds two.
14. **Google reader** (note for ticket 210).
    - Drops `etag` (kept as sync state), `kind`, `htmlLink`, `hangoutLink`, `created`, `updated`, `creator`, `conferenceData.signature` and `createRequest.status`.
    - Keeps `organizer` and `attendees[].self`/`organizer`.
    - `sequence` follows ticket 126.
15. **Tests against a real Google calendar** (checks in ticket 210, before its reader is finished):
    - a rule change while off-rule instances exist;
    - an import with an off-rule RECURRENCE-ID;
    - whether the RRULE text comes back unchanged;
    - `sequence` after an update;
    - what an invitee to a single Occurrence sees with `singleEvents=false`.
16. **Instance without its parent** (note for ticket 210). The Google reader joins an instance to its stored parent (`recurringEventId`). It treats the instance as a lone Exception only when no stored parent exists after the whole sync.
17. **Pending Repair tables** (code-only names).
    - `caldav_pending_repair`: one row per resource (Calendar, href) with its stage, *original pending* or *original sent* plus the new ETag.
    - `caldav_pending_derived`: one row per derived UID, deleted along with its resource's row. A trigger deletes the resource's row when its last derived row goes.
    - The original is rewritten once, removing all broken Exceptions.
    - Each request sends the **user's current version**. A derived Event the user deleted before it was created is dropped with no request.
    - A 412, or a new read of the href, deletes the resource's row and its derived rows.
18. **Where it's written.**
    - A **new ADR 0023**, "repair at read, Pending Repair", with Considered Options (i), (ii), keeping (b) as is, the Unimplemented Fields bent to the purpose, and sending the derived resource first. Short pointers from 0019 and 0022; 0022's consequence about Ignored Resources rewritten.
    - **ADR 0019** amended for the ticket 193 change, replacing the rejected option at line 80, plus "readers drop server-managed fields".
    - **ADR 0018** line 24: remove the in-place replacement exception.
19. **Tickets.**
    - **263, "Broken server shapes are repaired at read"** (M, blocked by 189):
      - the shared split step, including the import's (b) repair;
      - (a), (b), two Exceptions for one Occurrence, the Excluded Date case and the RANGE test;
      - removing `Holds::ExceptionsOfASingleEvent` (`core/src/sync/caldav/mod.rs:101`).

      Estimated 60–90k tokens. Taken alone, it leaves a consistent state: FreeCal holds the repaired form and the server keeps the broken one.
    - **264, "Repairs are sent back to the server"** (M at the upper edge, blocked by 263 and the Sender ticket):
      - the Pending Repair tables and recording them;
      - the two-step send;
      - the Guard and the Log line.

      Estimated 90–130k tokens. If the fake CalDAV server can't answer `If-Match` and `If-None-Match`, split that part off as its own ticket.
    - **Ticket 193:** new bullet, boxes and title, plus a comment. Also update `redesign-plan.md:132` and `redesign-layout.md:227`, and add 263 and 264 to `redesign-layout.md` "By phase".
    - **Notes** for tickets 210 and 126 and the CalDAV reader ticket; the **comment on ticket 74** for Q4.
    - Rebuild the tickets PDF afterwards (the `tickets-pdf` skill).

## Ticket 193 part, 2026-12-08 (Q23–Q28, all agreed)

23. **Undo after a normalising write.** Accepted. Since ADR 0020's 2026-11-28 change, Undo compares by field group: a server change in another group combines silently; one in the same group shows the dialog "changed on the server since". Add a test to 193: a server that only adds managed fields (DTSTAMP, `SCHEDULE-STATUS`) makes no Snapshot, and Undo works.
24. **An edit during the Outgoing Sync** is compared three ways with the read-back (Base = the sent version): a Server Event Merge, or a Conflict in the same group. It replaces ADR 0019's "sent as the user made it" and 193's consequence test.
25. **No origin of its own** for the server's form of FreeCal's write: a plain Incoming Sync Snapshot.
26. **Google (213)** answers every write with the stored event, so the same rule applies; note on 213 (drop the replacement function). Con: `sequence` or RRULE text changed on each write would refuse Undo until the reader drops them (Q15 checks).
27. **Same Database Transaction.** The server's form is written as an Incoming Sync Snapshot inside the Outgoing Sync's closing Database Transaction, after the marks move to the sent versions. A separate one would break ADR 0019's invariant: after a crash the stored ETag would match and the server's form would never be fetched until Mark Reconciliation.
28. **189's plan and writer take the caller's Database Transaction** (the Incoming Sync's or the Outgoing Sync's close), not one of their own. A bullet in 193 and a comment on 189. Con: the "one whole Database Transaction" guarantee is kept by the two callers, covered by a test each.

Facts: no extra requests in the new plan. The read-back exists in both plans; the next Incoming Sync finds the stored ETag equal and fetches nothing. Ticket 193 already sends others' changes found in the read-back through 189's plan and writer.

## Open: the final review and Q20–Q22

The user asked whether the new design beats the current plan, by code quality, robustness, maintainability, exception cases and UX. My verdict: keep it.

- **The ticket 193 part is clearly better.** The Calendar History becomes strictly append-only.
- **The repair of (a) is better.** Users see their Events instead of an Ignored Resource.
- **The repair of (b) is closer than first said.**
  - Today's display already shows off-rule Exceptions as extra Occurrences (`occurrences`, `core/src/event/mod.rs:842`, which also pairs two Exceptions for one Occurrence by first ID). So little code goes away; the gain is for later features (scopes, ticket 75, ticket 73).
  - Sending (b) repairs turns orphaned overrides into real Events in every client, possibly bringing back changes another user thought gone with the old rule.
  - "Delete all" of a series no longer takes the split-off orphan with it.
- **Other cons:**
  - ticket 264 is rarely run code;
  - this is the first time FreeCal writes to a server without a user action;
  - two tables and a trigger for a rare case.
- **Rejected alternative:** repair only (a) and keep (b) as today. It gives up the invariant that later features would profit from.

Questions put to the user, unanswered:

- **Q20 - Where the invariant is enforced.** Run the repair where every Event Version enters the Calendar History (the Snapshot writer in `history/`), not only in the reader. The Server Event Merge can *create* an off-rule Exception: the user changes Tuesday's Occurrence while the server changes the rule to Wednesdays. The user's own rule edits and the import also need it. The writer hands the repairs back to the Sync Engine to record. Recommended: yes. Con: the Snapshot writer needs the rule expansion and must return the repairs.
- **Q21 - Send (b) repairs lazily.** Recorded, but sent only when the user changes the original or a derived Event. (a) stays proactive. Recommended: yes, because no "ghosts" are pushed to other clients on a mere read. Con: two sending rules, and (b) shapes the user never touches stay broken on the server, which is harmless.
- **Q22 - Check how clients show orphaned Exceptions before ticket 264.** Apple Calendar, Thunderbird, Outlook via CalDAV, DAVx⁵ with Android calendars, Google. This becomes a task at the start of 264 and may revise Q21. Recommended: yes. Con: research effort.

## Facts gathered

- **Google research** (background agent, 2026-12-06; mostly "unclear" in primary sources):
  - `originalStartTime` is immutable. What happens to overrides when the rule changes is undocumented (Nylas says the ones that still fit are kept).
  - A lone instance whose parent the caller can't see is likely (secondary sources).
  - Incremental sync order is "unspecified".
  - The read-only fields are as in Q14. No primary source says Google normalises RRULE text.
  - Google refuses a `sequence` lower than the current one.
  - (a) has no Google counterpart.
- **What tickets already say:**
  - Ticket 126's comment of 2026-11-16 owns SEQUENCE.
  - Ticket 176 writes SEQUENCE back unchanged.
  - Ticket 177 puts `ical:SEQUENCE` in the Unimplemented Fields group.
  - Ticket 75 owns THISANDFUTURE.
- **Last ticket number:** 262. The new ones are 263 and 264.

## Rules for the next session

- Grilling format: numbered ❓ questions, each with a ➡️ recommendation and its strongest con. Ask the whole frontier each round.
- New terms need the user's approval.
- Edits by script assert that each old text occurs exactly once.
- Read narrow ranges of files.
- Commit only when asked, on the checked-out branch.
- Delete this file once its decisions are in the ADRs and tickets.
