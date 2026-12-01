# 239: A second copy of a calendar-level property RFC 5545 allows once is left out

**What to build:** from the review of 216. 216's once-only rule (`PropertyRule.once`, `core/src/ical/mod.rs`) covers the properties RFC 5545 allows once in a `VEVENT`. RFC 5545 §3.6 allows `CALSCALE` and `METHOD` once in a `VCALENDAR` too, and `PRODID` and `VERSION`. `METHOD` is dropped (216), and the writer sets `PRODID` and `VERSION` itself; only `CALSCALE` is left. The reader keeps a `CALSCALE` other than `GREGORIAN` in the calendar level of the tree, a second copy included, and the writer writes both back: a Conformance Breach (`.scratch/freecal-v1/conformance.md`, item 6).

- The `once` column means "allowed once in its component", and `VCALENDAR.CALSCALE` sets it. The reader leaves out a second calendar-level copy, reports it `Repeated` and lists it in `DROPPED`; the writer writes none from a tree and returns it as `LeftOut::Repeated` (the writer already tracks what each component holds, `Lines::holds`, `core/src/ical/write/mod.rs`).
- `ONCE_RULE`'s wording and `LeftOut::Repeated`'s doc follow, no longer saying "in a `VEVENT`".

Spec: "Untrusted content". ADR 0017 ("What the reader can't represent exactly"). `CODING_STANDARDS.md`, "Conformance". Layout: "By phase", Not scheduled, 239.

**Blocked by:** 216

**Status:** needs-triage

**Effort:** S

- [ ] A second `CALSCALE` in a text read: left out, reported as `Repeated`, listed in `DROPPED`
- [ ] A tree holding a second `CALSCALE` is written without it, and the writer returns it as Left Out
- [ ] `.scratch/freecal-v1/conformance.md` strikes item 6

## Comments

- 2026-12-01: From the review of 216. Strongest con: a second `CALSCALE` other than `GREGORIAN` is very rare in real texts (RFC 5545 defines no other value), so this is a rule for a case that may never occur; its cost is one column value and one branch in each of the reader and the writer.
