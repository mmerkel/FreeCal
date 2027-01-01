# 353: A resource the server leaves out of an answer isn't lost silently

**What to build:** An Incoming Sync lists a Calendar's changed resources, then asks for their text with `calendar-multiget` (`Client::multiget`, `core/src/caldav.rs`). A listed resource that the answer neither holds nor reports as gone, as when a server cuts a long answer short, is passed over: FreeCal keeps the new sync token, so the Event is missing, or stays at its old version, until it changes again or the next Full Fetch, and nothing says so. Every address asked for that the listing named is answered, or the Incoming Sync fails with an error and keeps the old sync token. The same holds for one asked for only because FreeCal holds it without an ETag, or for a takeover: being left out never means it is gone (decided 2027-01-01).

Spec: "Sync engine". ADRs 0019, 0021.

**Blocked by:** none

**Status:** ready-for-agent

**Effort:** S

**Version:** 0.1

- [ ] A listed resource left out of the answer makes the Incoming Sync fail: the Calendar shows a Sync Error and keeps its old sync token
- [ ] The next Incoming Sync whose answer is complete brings the resource in
- [ ] A resource FreeCal holds without an ETag, or asked for by a takeover, that the answer leaves out makes the Incoming Sync fail too; one the answer reports as gone (404) is gone

## Comments

- 2027-01-01: From the review of 194. The code was so before it. Strongest con: a server that always leaves out a resource it lists, such as one it can't read itself, would keep the whole Calendar in a Sync Error, where now all others sync.
- 2027-01-01, the user: into 0.1, as recommended. Still to decide before it is ready: what being left out means for a resource asked for only because FreeCal holds it without an ETag, or for a takeover.
- 2027-01-01, the user: agreed for now that being left out never means gone, so the ticket is ready. Alternative: take it for gone. Strongest con, accepted: a server that leaves out deleted resources without a word keeps the Calendar in a Sync Error.
