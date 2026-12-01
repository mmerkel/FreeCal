# 239: A second `CALSCALE` is left out; the Store Check compares the derived instants

**What to build:** from the review of 216, two small gaps of its checks, fused into one ticket (decided with the user, 2026-12-01).

**A second `CALSCALE`.** 216's once-only rule (`PropertyRule.once`, `core/src/ical/mod.rs`) covers the properties RFC 5545 allows once in a `VEVENT`. RFC 5545 §3.6 allows `CALSCALE` and `METHOD` once in a `VCALENDAR` too, and `PRODID` and `VERSION`. `METHOD` is dropped (216), and the writer sets `PRODID` and `VERSION` itself, so only `CALSCALE` is left. The reader keeps a `CALSCALE` other than `GREGORIAN` in the calendar level of the tree, a second copy included, and the writer writes both back: a Conformance Breach (`.scratch/freecal-v1/conformance.md`, item 6).

- The `once` column means "allowed once in its component", and `VCALENDAR.CALSCALE` sets it. The reader leaves out a second calendar-level copy, reports it `Repeated` and lists it in `DROPPED`; the writer writes none from a tree and returns it as `LeftOut::Repeated` (the writer already tracks what each component holds, `Lines::holds`, `core/src/ical/write/mod.rs`).
- `ONCE_RULE`'s wording and `LeftOut::Repeated`'s doc follow, no longer saying "in a `VEVENT`".

**The derived instants.** Every Event Version stores its derived UTC instants (`start_utc`, `end_utc`) beside its Event Times, for the window's range query (`store/sql/mod.rs`). They are computed when the row is written (`rule::span`, `core/src/event/rule.rs`), but nothing checks that they agree with the stored times: a row whose instants don't match shows its Occurrences in the wrong weeks or not at all, with no failure.

- The Local Store already records the time zone rules the instants were computed with (`app_state.time_zone_rules`, the IANA version `chrono_tz::IANA_TZDB_VERSION`), and on open, when they differ from the build's, recomputes the current Event Versions' instants (`recompute_instants`, `core/src/journal/mod.rs`; 179's trigger allows it for current rows only). After the open they match the build's rules.
- The Store Check (`store/check.rs`) reports a current Event Version whose `start_utc` or `end_utc` isn't the span of its fields, naming the row and the columns, never the values. An Event Version that isn't current keeps the instants of the rules it was written under and isn't checked.
- A recompute that changes an Event Version's instants is not a failure: it writes one Log line at info level, naming the old and new time zone rules and how many Event Versions changed (decided with the user, 2026-12-01). `recompute_instants` moves out of `journal/` if 182 hasn't removed that module yet.

Spec: "Local Store"; "Untrusted content". ADRs 0017 ("What the reader can't represent exactly"), 0018 ("Where the invariants are recorded"), 0021. `CODING_STANDARDS.md`, "Conformance". Layout: "Tables (end state)"; "By phase", P2, 239.

**Blocked by:** 216, 238

**Status:** ready-for-agent

**Effort:** M

- [ ] A second `CALSCALE` in a text read: left out, reported as `Repeated`, listed in `DROPPED`
- [ ] A tree holding a second `CALSCALE` is written without it, and the writer returns it as Left Out
- [ ] `.scratch/freecal-v1/conformance.md` strikes item 6
- [ ] The Store Check reports a current Event Version whose `start_utc` or `end_utc` differs from its span; a test breaks each by hand and sees it reported
- [ ] Opening a Local Store whose recorded time zone rules differ from the build's recomputes the instants and writes one info Log line with the two versions and the count changed; a test sets other rules and sees the line
- [ ] Every test through the core interface passes with the checks on

## Comments

- 2026-12-01: From the review of 216. Strongest con of the `CALSCALE` part: a second `CALSCALE` other than `GREGORIAN` is very rare in real texts (RFC 5545 defines no other value), so it is a rule for a case that may never occur; its cost is one column value and one branch in each of the reader and the writer.
- 2026-12-01: Fused with the former 240 (with the user): both small, both from 216's review. Strongest con: one ticket with two unrelated outcomes; a problem in one holds back the other. The con of 240, instants that change with the time zone rules, is answered by the rules version the Local Store already records: the check covers current Event Versions, which the open recomputes, and a recompute writes an info Log line, not a failure.
- 2026-12-01: Promoted by the user and placed in P2 after 238, before 180: it extends the Property Rules 238 changes and the Store Check 216 grew, while both are fresh. Blocked by 238 so the two don't change `ical/` at once.
