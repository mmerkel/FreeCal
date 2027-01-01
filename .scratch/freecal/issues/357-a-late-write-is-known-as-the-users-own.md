# 357: A write the server finishes late is known as the user's own

**What to build:** A gateway can answer 504 for a write while the server behind it goes on with it, and a connection can drop meanwhile. If the server finishes the write only after the Incoming Sync that ends the same sync, that Incoming Sync found the old version and removed the Unconfirmed Sent Change (349). With no change of the user's since, nothing goes wrong: the change is sent again, and both sides turn out equal. If the user edited the Event again, the late write is taken for someone else's change and replaces the newer edit, which stays in the Calendar History. If the user took the change back, it comes back.

Each write is conditional on the ETag FreeCal holds (`If-Match`, or `If-None-Match: *` for a new resource), so finding the old version proves nothing: the late write can still succeed. Proposed: an Unconfirmed Sent Change goes only on proof:

- **The server holds another version,** or the resource is gone: the late write has arrived, or can't succeed any more. If it is what was sent, it is the base of the comparison, as today.
- **A later write of that UID succeeded:** it changed the ETag, so the late one fails. So the record holds every version sent since the last proof, not only the last, and the Incoming Sync compares with each.
- **Time, for a change taken back,** as nothing is left to send: with the first successful Incoming Sync that begins more than an hour after the send. The hourglass and the quit dialog count it only until the first look, as today.

What surely wasn't taken (a 4xx but 408, no connection) keeps removing the record at once.

Spec: "Sync engine". ADR 0019, "An Outgoing Sync".

**Blocked by:** none

**Status:** needs-triage

**Effort:** M

**Version:** unassigned

- [ ] A write answered with a 504 and stored after the Incoming Sync that follows, the Event edited again: the newer edit is on both sides after the next syncs, with no Server Event Replacement
- [ ] The same with the change taken back, a deletion undone and a new Event deleted again: each stays as the user left it
- [ ] Two writes in a row whose answers were lost, the first stored late: known as the user's own
- [ ] The record goes with a successful later write, with another version found, and after the hour; the hourglass of a change taken back goes after the first look

## Comments

- 2027-01-01: From 349, decision 4, discussed with the user, who wants it triaged later. It is very unlikely: it needs an unclear answer, a server that finishes only after the Incoming Sync right behind it, and another change of that Event by the user in between. The common case, an answer lost after the server stored the write, is 349's.
  - **Cons of the proposal:** the hour is a guess; the same change made by the user on another device within it is taken for the late write and undone; a server that checks the ETag long before it stores the write can still overwrite a newer edit.
  - **Alternatives:** one more sync by default (a guess too; the user wasn't convinced). Storing the kind of answer (all unclear ones need the same treatment, as a 500 can come from a gateway too). Sending the old version again for a change taken back (no time limit, but one more write; a server may keep the ETag for the same text; can't cover a new Event deleted again). Leaving it as it is.
