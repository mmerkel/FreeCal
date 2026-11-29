# 233: A Known Server Resource is held by its path

**What to build:** follow-up to 226. The Mirror keeps each Known Server Resource at its href as the server gave it (`write_object`, `ignore_resource`, `core/src/store/sql/mirror/caldav.rs`), but a write keeps the path it wrote to (`Client::put`, `core/src/caldav.rs`). One object can so be held under two hrefs, a path and an absolute URL, as a Server Object and as an Ignored Resource. An Incoming Sync compares them by path (`Client::changes`, `core/src/caldav.rs`), collecting what FreeCal holds into a map keyed by the path (`held`), which keeps one of the two without a word: the other's removal or new version is missed (ADR 0021).

- The Mirror holds every Known Server Resource by its path in the Calendar's server, made by the one rule for a member's address (`member_url`, `core/src/caldav.rs`), whatever form the server gave; the Local Store then refuses a second one at the same path (its unique index on Calendar and href).
- `changes` no longer turns stored hrefs into paths, as they are paths; two Known Server Resources at one path can't be held.
- No code for Local Stores of older versions (no real ones exist).

Spec: "Sync", "Untrusted content". ADRs 0015, 0021. Layout: "The Incoming Sync: `IncomingSyncPlan`".

**Blocked by:** none

**Status:** needs-triage

**Effort:** S

- [ ] A Server Object fetched with an absolute href is held at its path, and a later answer giving it as a path finds it held
- [ ] `changes` takes the held paths as they are; no map of held resources can lose one
- [ ] The Server Objects of the tests that set hrefs by hand (`core/tests/caldav_sync.rs`) hold paths

## Comments

From the review of 226. Strongest con: the Mirror no longer keeps the href exactly as the server gave it, so a server that tells objects apart by a part of the URL other than the path (none known; RFC 4918 §8.3 lets an href be a path or an absolute URL for the same resource) would be read wrongly.
