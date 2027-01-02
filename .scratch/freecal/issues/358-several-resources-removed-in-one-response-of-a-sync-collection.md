# 358: Each resource a sync-collection answer reports as removed in one response is gone

**What to build:** A server may report several removed resources in one `response` of its answer to `sync-collection` (RFC 4918 §14.24: several `href`s beside one `status`). FreeCal reads only the first (`Client::sync_collection`, `core/src/caldav.rs`) and keeps the new sync token, so the Events of the others stay in the Calendar until the next Full Fetch, and nothing says so. Every address of such a `response` counts, as in the answer to `calendar-multiget` since 353. One with an error status other than 404 is listed for the fetch likewise, each address of it.

Spec: "Sync engine". ADRs 0019, 0021.

**Blocked by:** none

**Status:** needs-triage

**Effort:** S

**Version:** unassigned

- [ ] Two resources reported as removed (404) in one `response` of a `sync-collection` answer are both gone after that Incoming Sync
- [ ] A `response` with several addresses and another status loses none of them without a word

## Comments

- 2027-01-02: From the review of 353. Strongest con: RFC 6578 asks for a `response` for each removed resource, and no server is known to do otherwise, so it may never matter.
- 2027-01-02, the user: no version for now, as no server is known to report removed resources this way.
