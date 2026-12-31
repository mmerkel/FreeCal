# 233: A Known Server Resource is held by its path

**What to build:** follow-up to 226, after 187 has taken the text out of `caldav_server_object`. The CalDAV table and `caldav_ignored_resource` keep each Known Server Resource's href as the server gave it (`write_object`, `ignore_resource`, `core/src/store/sql/mirror/caldav.rs`), but a write keeps the path it wrote to (`Client::put`, `core/src/caldav.rs`). RFC 4918 lets a server give the same resource's href as a path or as a full URL, so one resource can be held under two hrefs that the Local Store's unique index on Calendar and href tells apart: a resource written by FreeCal at `/alice/work/a.ics` with UID A, whose UID becomes B on the server and which the server then answers as `https://dav.example.org/alice/work/a.ics`, is held twice, as the insert of UID B clashes with neither UID A's row nor its href text. An Incoming Sync compares by path (`Client::changes`, `core/src/caldav.rs`), collecting what FreeCal holds into a map keyed by the path (`held`), which keeps one of the two without a word: the other's removal or new version is missed, and the lookup of a UID by href (`uid_at`) misses the other form too (ADR 0021).

- The CalDAV table and the Ignored Resources hold every href as its path in the Calendar's server, made by the one rule for a member's address (`member_url`, `core/src/caldav.rs`), whatever form the server gave; the unique index then refuses a second row at the same path.
- `changes` takes the stored hrefs as the paths they are; two Known Server Resources at one path can't be held.
- No code for Local Stores of older versions (no real ones exist).

Spec: "Sync", "Untrusted content". ADRs 0019 ("Server Objects", "One CalDAV resource per href and per UID"), 0021. Layout: "Tables (end state)" (`caldav_server_object`, `caldav_ignored_resource`); "The Incoming Sync: `IncomingSyncPlan`".

**Blocked by:** 187

**Status:** ready-for-agent

**Effort:** S

**Version:** unassigned

- [ ] A test first shows the case above holding two rows at one path and the old UID's Event left behind, then the fix holds one
- [ ] A resource fetched with a full-URL href is held at its path, and a later answer giving it as a path finds it held, in the CalDAV table and as an Ignored Resource
- [ ] `changes` takes the held paths as they are; no map of held resources can lose one
- [ ] The tests that set hrefs by hand (`core/tests/caldav_sync.rs`) hold paths

## Comments

From the review of 226. Strongest con: the CalDAV table no longer keeps the href exactly as the server gave it, so a server that tells resources apart by a part of the URL other than the path (none known) would be read wrongly.

2026-11-29: reworded for ADR 0019 (the Mirror's text goes in 187; the CalDAV table keeps the Calendar, UID, href and ETag, so the two href forms outlive it) and blocked by 187, not folded into it: 187 is already M, and 233 reads the Incoming Sync's comparison and the Ignored Resources, which 187 doesn't touch. Strongest con: `write_object` is changed twice, by 187 and by this ticket. The case above is read from the code, not yet reproduced; the first box reproduces it.
