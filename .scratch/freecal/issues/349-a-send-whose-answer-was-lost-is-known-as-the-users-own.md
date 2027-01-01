# 349: A send whose answer was lost is known as the user's own

**What to build:** If a send reaches the server but its answer doesn't reach FreeCal (the connection drops, FreeCal stops), the server's Current-Version Mark stays on the version before it. The next Incoming Sync then takes the user's own sent version for a change on the server (ADR 0019, "An Incoming Sync"). That is harmless while the user's version is still the one sent, as both sides agree. If the user changed the Event again in between:

- **They took the change back** (Ctrl+Z, an edit back by hand, or the deletion of an Event just created): only the server seems to have changed the Event, so the change they took back returns, without an Unsent Change, a Snapshot of theirs to undo, or a replacement that 332 could show. Seen against Radicale in the review of 189: "Standup here", undone, came back; an Event created and deleted came back.
- **They changed it further:** both sides seem to have changed it, so the server's version, their own older one, replaces the newer one. 332 shows that one.

Before its requests, an Outgoing Sync records which Entry Versions it is about to send (none for a deletion). Its closing Database Transaction (192) removes the record of what was answered. An Incoming Sync that fetches a UID with such a record, and finds that the server holds what was sent, compares with the sent versions as `Base`; the user's later change is then the only one and is sent. If the server holds anything else, the record says nothing and the comparison is as today. Either way the record goes with that Incoming Sync.

**Where it is kept:** a table of its own in the Local Store, one row per Event Entry being sent, naming the Entry Version sent, empty for a deletion. It is a reference only, without content, and the table is normally empty. The Entry Version it names must belong to its Event Entry and stays while it is named, as with the server's Current-Version Mark (ADR 0023). ADRs 0019 and 0023 follow.

Strongest alternative: let the Incoming Sync look for the fetched content among the Event's older Entry Versions, with nothing stored. Its con: a change on the server back to an older content, made by someone else, would be taken for the user's own send and be overwritten.

Spec: "Sync engine"; "Calendar History". ADRs 0019 ("An Outgoing Sync", "The invariant"), 0021, 0027.

**Blocked by:** 192

**Status:** done

**Effort:** M

**Version:** 0.1

- [x] Each against Radicale through `RewritingProxy`, the answer to the write lost after the server stored it: an edit then undone, an edit then edited back by hand, and an Event created then deleted are as the user left them after the next sync, here and on the server
- [x] An edit whose answer was lost, then edited further: the newer edit is sent, with no Server Event Replacement
- [x] Someone else's change after the lost answer: the server's version wins as today
- [x] An edit whose answer was lost, with no change since: the sides agree, and no Snapshot is made
- [x] The Store Check passes after every scenario, a stop between the request and the closing Database Transaction included
- [x] "Unanswered Send" is renamed to **Unconfirmed Sent Change** in the code, the schema and every document that uses it but older ticket comments, and `GLOSSARY.md` has the term, with a line in "Outgoing Sync"

## Comments

- 2027-01-01: From the review of 189. Strongest con: one more stored state of the sync, and a write to the Local Store before each Outgoing Sync, for a case that needs a lost answer and a change of the user's before the next sync. To decide at triage: whether 0.1 needs it, as the change that comes back is silent there (ADR 0021). Nothing is lost for good: the user's state stays in the Event's History.
- 2027-01-01, the user: into 0.1, with the state kept as described above. The user wrote "before 192"; the coordinator had proposed after it, as the closing Database Transaction is 192's. **The order is open**; until the user settles it, the ticket stays blocked by 192.
- 2027-01-01, the user: after 192. The server's Current-Version Mark stays on the Event Entry's row and doesn't move into this table: the mark is permanent and the table normally empty, an empty field would be ambiguous, and each reading of what to send would need one more join (ADR 0023).
- 2027-01-01: Started from commit 9c6fe1b.
- 2027-01-01 (build): Built. Before its requests an Outgoing Sync records the Entry Versions it sends (`unanswered_send`); its closing Database Transaction removes what was answered. The next Incoming Sync compares with the sent versions as the base where the server holds them, and removes the rest.
  - **Decisions, for review** (the user was away):
    1. While a Calendar has such a record, its sync runs an Incoming Sync first, then the Outgoing and the Incoming Sync as always. The box asks for the user's state on the server "after the next sync", and a second Outgoing Sync would overwrite the record. Alternative: keep the order, and send one sync later. Strongest con: one more Incoming Sync, at every sync while a server keeps refusing one Event, and a failing Incoming Sync holds back that Calendar's sends.
    2. The record covers every Event Entry of a UID sent, not only the differing ones, as the resource is sent whole. Alternative: only what differs. Strongest con: more rows for a Recurring Event with many Exceptions.
    3. Every failed request keeps the record, a refusal with a status too, as a gateway's 504 may hide a write the server took. Alternative: keep it only without an HTTP answer. Strongest con: a plain refusal (413, 507) keeps a record it doesn't need, which costs decision 1's Incoming Sync.
    4. A finished Incoming Sync removes all records of its Calendar, also of UIDs it didn't fetch: their ETag is unchanged, so the server didn't take the write. Alternative: only the fetched UIDs. Strongest con: a server still working on a request whose connection dropped may take it after that Incoming Sync; then it is as before this ticket.
    5. A new Event whose address is still kept for another UID (192, decision 11) keeps its record, as it is treated as if FreeCal had stopped there. Alternative: remove it. Strongest con: the record then says "unanswered" of a send that was answered.
    6. The writes sit in `core/src/store/sql/caldav.rs` under the Sync Engine's Write Permission, beside those of a Send Failure, though the table isn't CalDAV's own. Alternative: a file for both. Strongest con: Google's Sender (0.x) will call into a file named after CalDAV.
  - **Builds on:** 192, decisions 1, 2 and 11; 188, decision 1.
  - **Near misses:** (a) Between the lost answer and the next sync, an edit taken back shows no Unsent Mark and gives no quit warning, though the server holds the edit. (b) A server that stores another form than was sent never matches the record, so there it is as before; ticket 193's read-back doesn't help, as it needs the answer.
  - **Layout plan, changed:** the table `unanswered_send`, and the order of decision 1.
  - **New terms:** Unanswered Send (glossary): the record, kept from before an Outgoing Sync's requests, of the Entry Versions it sends of a UID, until the answer is recorded or an Incoming Sync has compared. ADRs 0019 and 0023 use it; `GLOSSARY.md` gets it, with a line in "Outgoing Sync", once approved. Code only: `unanswered_send`, `has_unanswered_sends`, `set_unanswered_send`, `delete_unanswered_send`, `delete_unanswered_sends`, `Tried::Unanswered`, `all_recorded`, `server_holds_the_base`.
  - **Tests:** in `core/tests/server_mark.rs` against Radicale, a deletion undone included; the rules in `core/src/sync/plan.rs`. The stop is now a trigger that fails the closing Database Transaction, also in 192's tests of it. `RewritingProxy` loses the answers to `DELETE` too. Switched off: none.
  - Follow-up tickets: none; a comment on 185.
  - Conformance Breaches: none
- 2027-01-01: Review of 9c6fe1b..a97562e.
  - **Fixed, serious:** a send that never reached the server kept its record too. Offline, the user deletes an Event, the sync fails, they undo; someone else deletes it on the server: the deletion matched the record, and the next sync would have made the Event on the server again. The record now stays only where the server may have taken the write: an answer lost after connecting, a 408 or 5xx, an answer that isn't CalDAV, or a stop of FreeCal. This narrows decision 3 and amends ADR 0019, "An Outgoing Sync". Strongest con: it takes ureq's own resolver and connector, from a part of ureq that a minor release may change.
  - **Fixed, serious:** an Event without a time zone never matched its record once the user had deleted it or given it a time with a zone, if the Display Time Zone had changed since its zone was pinned: the deleted Event came back. What was sent is now read in the Pinned Zone it was sent with.
  - **Fixed:** tests for a failing extra Incoming Sync (the record stays, nothing is sent, the next sync resolves it), for a Recurring Event whose Exception went with the edit sent, and for a write failing with a 507. Recording a send fails where the UID still has a record, instead of overwriting one. Renamed: `answered` to `remove_unanswered_send`, `keep_why` to `record_send_failure`, `incoming_sync` in `core/src/sync/mod.rs` to `run_incoming_sync`. Comments, the spec, the layout plan, `CODING_STANDARDS.md` and ADRs 0019 and 0023 say what the record changes.
  - **Places the amended ADR sentences govern:** what an Event's base is: `UidPlan::new`, which takes the sent versions, and `match_exceptions`, which takes the same base. Nothing of a Calendar is sent before its records are compared: `sync_calendar`, the only caller of the Sender. Who writes the records: `DatabaseTransaction` methods that ask for the Sync Engine's Write Permission, called by the Sender and by CalDAV's Incoming Sync. What keeps an Entry Version: the foreign key of `unanswered_send`. The server's marks: moved only by `server_took` and the Incoming Sync's writer, as before.
  - **Decisions 1 and 3 together, judged:** the con of decision 1 is wrong. A server refusing one Event costs no Incoming Sync at every sync: a plain refusal (4xx) now keeps no record, and after a 5xx the Incoming Sync that ends the same sync removes it (tested). The extra one runs only after a lost answer, a stop, or an Incoming Sync that failed. **Decision 1 stays, for review**, with its real strongest con: while a Calendar has a record and its Incoming Syncs keep failing, none of its changes are sent, those of other UIDs neither. The Calendar shows its Sync Error or Offline, the Unsent Marks stay, and nothing is lost. Alternative: after such a failure still send the UIDs without a record; con: two rules for what an Outgoing Sync sends.
  - **Decision 3, for review, as narrowed above.** Strongest con: a server or gateway that answers 4xx although the write went through loses the record; then it is as before this ticket.
  - **Decision 4, for review,** its con is stronger than stated: a server finishing a write after its gateway's 504 may do so after the Incoming Sync that ends the same sync, which has then removed the record.
  - **Decisions 2, 5 and 6, for review,** as built.
  - **Near miss (a), judged, decision 7, for review:** it stays as built. The sync that failed shows as Offline or a Sync Error, and the next sync or start sends the change taken back. The gap is quitting without a warning while the server holds the edit, so the user's other devices show it until FreeCal runs again. Proposed on ticket 18: the quit flow counts a Calendar with an Unanswered Send as unsent. Strongest con: "unsent" would then no longer be only what differs between the marks (ADR 0019, "What to send").
  - **Near miss (b), added to:** an Event of which the writer leaves something out that iCalendar can't hold never matches its record either.
  - **Near miss (c):** where a connection broke before the server took the write, and someone else then made the same change, it is taken for the user's own. FreeCal can't tell the two apart.
  - **Declined:** one helper for the join of the record's other SQL statements (con: it is written in several places); the repeated match on the Provider, which the standards ask for; another name than "Unanswered Send" because it also covers a 5xx (con: such a send had an answer, only not one that tells). `GLOSSARY.md` waits for the approval.
  - **New terms,** besides the build's (code only): `surely_not_taken`, `NotConnected`, `not_connected`, `Marking`, `sent_pinned_zones`, `SENT_ENTRY_VERSIONS`, `remove_unanswered_send`, `record_send_failure`, `run_incoming_sync`, `UidSides::sent`.
  - Near miss: decision 1, the order of the syncs while a Calendar has a record: 193 builds on it, but it is one condition in `sync_calendar`, so changing it later stays small.
  - Follow-up tickets: none; a comment on 18.
  - Conformance Breaches: none
- 2027-01-01, the user, on the new term: **Unconfirmed Sent Change** (glossary) instead of Unanswered Send, as the pairing with Unsent Change matters most. Strongest con: the record covers all that was sent of a UID, unchanged Exceptions and deletions too, and the write may never have arrived. Code names follow it (`unconfirmed_sent_change`). To build after 194, whose build was under way.
- 2027-01-01, the user, on decision 7: the quit flow counts it, and so do the Unsent Mark and the sidebar's count (18), removing a Calendar or an Account (209) and setting the read-only mark (200). What to send and the Mass-Change Guard (201) stay as they are, as an Incoming Sync goes first.
- 2027-01-01, decision 4 (late writes) is being discussed with the user.
- 2027-01-01: Started from commit 99208d4.
- 2027-01-01 (build of the rename): the last box. Names, comments and documents only; no behaviour changed, decision 4 (late writes) untouched and still open. The names in the comments above are the old ones, as history, also in 18, 185 and 193.
  - **Glossary:** Unconfirmed Sent Change is in `GLOSSARY.md`, "Internals", after "Outgoing Sync", whose entry says when the record is made. The "(new term)" marks are gone from it in ADR 0019 and from the names that only follow it.
  - **Names:** the table `unanswered_send` is `unconfirmed_sent_change`, changed in place, as no old Local Stores exist. So are `Store::unconfirmed_sent_change`, `has_unconfirmed_sent_changes`, `set_unconfirmed_sent_change`, `delete_unconfirmed_sent_change`, `delete_unconfirmed_sent_changes`, `remove_unconfirmed_sent_change` and `Tried::Unconfirmed`, and the tests' names.
  - **Decision, for review:** the glossary says the record is one per Calendar and UID, as the code has it, while 18 counts per Event Entry. Alternative: one per Event Entry, as the table's rows. Strongest con: a reader of 18 has to keep "one record" and "what it counts as" apart.
  - **Still marked (new term, code only):** `all_recorded`, `SENT_ENTRY_VERSIONS`, `sent_pinned_zones`, `Tried::Unconfirmed` and the others of the two comments above that don't carry the term.
  - Builds on: none. Switched-off tests: none. Follow-up tickets: none.
  - Conformance Breaches: none
- 2027-01-01: Review of 99208d4..64a9b70, the rename alone. Both axes were checked in one session, without sub-agents, in proportion to a rename.
  - **Checked:** with the new names put back to the old ones, the Rust code other than comments is the same, but for the wrapping and two tests' names. The old term is left only in ticket comments and in the glossary's "Avoid" line. `GLOSSARY.md`, ADRs 0019 and 0023 and the code agree on what the record holds, who writes it and when it goes.
  - **Fixed:** two comments and a sentence of ADR 0019, "An Outgoing Sync", still said that what was "answered" loses its record, in the sense of the old name. That wasn't true: a 5xx is an answer too, and keeps it. They now say what the server took, or what is known. The rule itself is as decided.
  - **Fixed:** the glossary let the record go with the next Incoming Sync; it is the next one that succeeds, as a failing one keeps it. Its line in "Outgoing Sync" stands where it belongs in time, before the requests.
  - **Fixed:** comments the longer name had left badly wrapped.
  - **Declined:** removing "Unanswered Send" from the glossary's "Avoid" line. It leads from the old ticket comments (18, 185, 193) to the term. Strongest con: the old name stays in one document.
  - **Decision of the rename (one record per Calendar and UID), still for review:** as built; it agrees with the code. It is wording, so no `Stop:`. Decision 4 (late writes) is open with the user, untouched.
  - New terms: none. Follow-up tickets: none.
  - Conformance Breaches: none
- 2027-01-01, the user, on the decisions the part's report listed to keep as built: ok, they stay, the internal ones and the code names of the comments above included. Decision 4 (late writes) isn't among them: it is still being discussed.
- 2027-01-01, the user, on decision 4 (late writes): stays as built here; the better rule worked out with the user is ticket 357, to be triaged.
