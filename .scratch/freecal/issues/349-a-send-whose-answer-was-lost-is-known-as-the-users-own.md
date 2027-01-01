# 349: A send whose answer was lost is known as the user's own

**What to build:** If a send reaches the server but its answer doesn't reach FreeCal (the connection drops, FreeCal stops), the server's Current-Version Mark stays on the version before it. The next Incoming Sync then takes the user's own sent version for a change on the server (ADR 0019, "An Incoming Sync"). That is harmless while the user's version is still the one sent, as both sides agree. If the user changed the Event again in between:

- **They took the change back** (Ctrl+Z, an edit back by hand, or the deletion of an Event just created): only the server seems to have changed the Event, so the change they took back returns, without an Unsent Change, a Snapshot of theirs to undo, or a replacement that 332 could show. Seen against Radicale in the review of 189: "Standup here", undone, came back; an Event created and deleted came back.
- **They changed it further:** both sides seem to have changed it, so the server's version, their own older one, replaces the newer one. 332 shows that one.

Before its requests, an Outgoing Sync records which Entry Versions it is about to send (none for a deletion). Its closing Database Transaction (192) removes the record of what was answered. An Incoming Sync that fetches a UID with such a record, and finds that the server holds what was sent, compares with the sent versions as `Base`; the user's later change is then the only one and is sent. If the server holds anything else, the record says nothing and the comparison is as today. Either way the record goes with that Incoming Sync.

**Where it is kept:** a table of its own in the Local Store, one row per Event Entry being sent, naming the Entry Version sent, empty for a deletion. It is a reference only, without content, and the table is normally empty. The Entry Version it names must belong to its Event Entry and stays while it is named, as with the server's Current-Version Mark (ADR 0023). ADRs 0019 and 0023 follow.

Strongest alternative: let the Incoming Sync look for the fetched content among the Event's older Entry Versions, with nothing stored. Its con: a change on the server back to an older content, made by someone else, would be taken for the user's own send and be overwritten.

Spec: "Sync engine"; "Calendar History". ADRs 0019 ("An Outgoing Sync", "The invariant"), 0021, 0027.

**Blocked by:** 192

**Status:** ready-for-agent

**Effort:** M

**Version:** 0.1

- [ ] Each against Radicale through `RewritingProxy`, the answer to the write lost after the server stored it: an edit then undone, an edit then edited back by hand, and an Event created then deleted are as the user left them after the next sync, here and on the server
- [ ] An edit whose answer was lost, then edited further: the newer edit is sent, with no Server Event Replacement
- [ ] Someone else's change after the lost answer: the server's version wins as today
- [ ] An edit whose answer was lost, with no change since: the sides agree, and no Snapshot is made
- [ ] The Store Check passes after every scenario, a stop between the request and the closing Database Transaction included

## Comments

- 2027-01-01: From the review of 189. Strongest con: one more stored state of the sync, and a write to the Local Store before each Outgoing Sync, for a case that needs a lost answer and a change of the user's before the next sync. To decide at triage: whether 0.1 needs it, as the change that comes back is silent there (ADR 0021). Nothing is lost for good: the user's state stays in the Event's History.
- 2027-01-01, the user: into 0.1, with the state kept as described above. The user wrote "before 192"; the coordinator had proposed after it, as the closing Database Transaction is 192's. **The order is open**; until the user settles it, the ticket stays blocked by 192.
- 2027-01-01, the user: after 192. The server's Current-Version Mark stays on the Event Entry's row and doesn't move into this table: the mark is permanent and the table normally empty, an empty field would be ambiguous, and each reading of what to send would need one more join (ADR 0023).
