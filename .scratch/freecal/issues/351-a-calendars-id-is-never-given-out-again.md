# 351: A Calendar's ID is never given out again

**What to build:** `calendar.id` and `account.id` are plain row IDs, so SQLite gives the highest one out again once its row is deleted. A sync names its Calendar by that ID while its requests run, and removing a Calendar doesn't wait for its sync. So where the user removes the newest Calendar during a sync and adds another before the answer arrives, the sync writes what it fetched or sent of the old Calendar into the new one. The IDs of Event Entries, Entry Versions and Snapshots are never given out again (`AUTOINCREMENT`, ADR 0023); these two get the same.

Spec: "Sync engine". ADRs 0019, 0023.

**Blocked by:** none

**Status:** needs-triage

**Effort:** S

**Version:** unassigned

- [ ] A Calendar added after the newest one was removed has an ID of its own; likewise an Account
- [ ] A Calendar removed while a write runs, with another added before the answer, gets nothing of the old one (against Radicale, with a held answer)

## Comments

- 2027-01-01: From the review of 193. Strongest con: a change to the schema for a case that needs a Calendar removed and another added within one request, which so far nobody has seen.
