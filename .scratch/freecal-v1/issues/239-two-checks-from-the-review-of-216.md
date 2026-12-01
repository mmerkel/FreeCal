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

**Status:** done

**Effort:** M

- [x] A second `CALSCALE` in a text read: left out, reported as `Repeated`, listed in `DROPPED`
- [x] A tree holding a second `CALSCALE` is written without it, and the writer returns it as Left Out
- [x] `.scratch/freecal-v1/conformance.md` strikes item 6
- [x] The Store Check reports a current Event Version whose `start_utc` or `end_utc` differs from its span; a test breaks each by hand and sees it reported
- [x] Opening a Local Store whose recorded time zone rules differ from the build's recomputes the instants and writes one info Log line with the two versions and the count changed; a test sets other rules and sees the line
- [x] Every test through the core interface passes with the checks on

## Comments

- 2026-12-01: From the review of 216. Strongest con of the `CALSCALE` part: a second `CALSCALE` other than `GREGORIAN` is very rare in real texts (RFC 5545 defines no other value), so it is a rule for a case that may never occur; its cost is one column value and one branch in each of the reader and the writer.
- 2026-12-01: Fused with the former 240 (with the user): both small, both from 216's review. Strongest con: one ticket with two unrelated outcomes; a problem in one holds back the other. The con of 240, instants that change with the time zone rules, is answered by the rules version the Local Store already records: the check covers current Event Versions, which the open recomputes, and a recompute writes an info Log line, not a failure.
- 2026-12-01: Promoted by the user and placed in P2 after 238, before 180: it extends the Property Rules 238 changes and the Store Check 216 grew, while both are fresh. Blocked by 238 so the two don't change `ical/` at once.
- 2026-12-01: Started from commit 5b3256b.
- 2026-12-01: Implemented.
  - **Decision, for review: a second `CALSCALE` counts across all the `VCALENDAR`s of one text.** The reader puts the calendar level of every `VCALENDAR` of a text on its holder, and the writer writes them all into one `VCALENDAR`, so the reader leaves out every `CALSCALE` after the text's first, reported `Repeated`, a `GREGORIAN` it drops counting as a first copy. Strongest con: a text of two `VCALENDAR`s, each with its own `CALSCALE` as RFC 5545 allows, is reported as an RFC violation it isn't, and loses the second value.
  - **Decision, for review: the recompute writes its Log line only when an Event Version's instants changed.** A new Local Store records no rules, so every first open would log "0 changed" otherwise. Strongest con: an update of the time zone rules that changes no instant leaves no trace in the Log.
  - **Decision, for review: `RfcViolation::Repeated` holds its rule's path** (`VEVENT.SUMMARY`, `VCALENDAR.CALSCALE`), so its Log text names the component ("a VCALENDAR has CALSCALE more than once"). Strongest con: the reader's tests and the Log text change for every once-only property, not only `CALSCALE`.
  - `CALSCALE`: `VCALENDAR.CALSCALE` sets `once` (`ical/mod.rs`); `DROPPED` lists it under both its dropped value and `ONCE_RULE`, as a row that drops only some values; `ONCE_RULE`, `PropertyRule.once`, `once(...)` and `LeftOut::Repeated` say "once in its component". The reader (`read_roots`, `ical/read/mod.rs`) and the writer (`write_without_read_back`, `ical/write/mod.rs`, by `Lines::holds`) leave out a second copy.
  - Instants: the Store Check's `instants_are_spans` (`store/check.rs`) reads the current Event Versions through `current_instants` (`store/sql/mod.rs`) and names the row and the columns. `recompute_instants` moved from `journal/` to `history/mod.rs`, which writes the instants (`history::write_instants` went into it); it reads `current_event_instants` (was `all_event_fields`), writes only those that changed and logs `instants_recomputed`, which passes the recorded rules, untrusted, through `logged()` and has a test of its own. `tests/event_times.rs` captures the Log line.
  - The Store Check's unit tests' rows got instants that are their spans.
  - Switched-off tests: none turned off or on.
  - New terms: none; `EventInstants` (`store/sql/mod.rs`) is a type alias for clippy, an Event Version's ID, fields and derived instants.
  - Conformance Breaches: ends item 6, a second `CALSCALE` written back.
- 2026-12-01: The user accepts the three decisions. On the first: a CalDAV resource holds one `VCALENDAR` (RFC 4791), so two from a server break a rule; an `.ics` stream of several is legal (RFC 5545), and its Log line then names a violation the file didn't commit, kept as a case too rare for a violation kind of its own.
