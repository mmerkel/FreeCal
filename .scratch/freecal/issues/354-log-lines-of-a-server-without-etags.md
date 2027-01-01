# 354: A server without ETags doesn't repeat Log lines at every sync

**What to build:** A CalDAV resource the server gives no ETag for is fetched and read again by every Incoming Sync. Each time the Log gets its RFC violations (`log_violations`), what was left out outside its Events (`log_left_out_of_calendar_level`) and, for an Ignored Resource, the line saying so (`ignore_resource`, `core/src/sync/caldav/incoming.rs`), against ADR 0021, "Once per finding". The Log starts again empty at 1 MB, so the repeated lines push out the ones that mattered. Each is written once per finding. Since the review of 197 the line of what FreeCal wouldn't write back is, by the mark kept for it; the others have nothing stored to compare with, so decide what is: a hash of the text in place of the ETag, or a set held while FreeCal runs.

Spec: "Sync engine". ADRs 0019, 0021.

**Blocked by:** none

**Status:** needs-triage

**Effort:** S

**Version:** 0.4

- [ ] Two Incoming Syncs of an unchanged resource without an ETag that breaks RFC 5545 write its Log lines once
- [ ] The same for an Ignored Resource without an ETag
- [ ] A changed resource without an ETag has its Log lines again, what FreeCal wouldn't write back among them

## Comments

- 2027-01-01: From the review of 197. The lines were so before it (194, decision 6). Strongest con: servers without ETags are rare, as RFC 4791 (5.3.4) requires them, and a stored hash is a second way to tell a version beside the ETag.
- 2027-01-01, the user: 0.4.
