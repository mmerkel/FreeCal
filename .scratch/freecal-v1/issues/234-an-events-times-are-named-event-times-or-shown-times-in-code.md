# 234: An Event's times are named Event Times or Shown Times in code

**What to build:** follow-up to 231. `GLOSSARY.md` lists "When" as a word to avoid for **Event Times** and **Shown Times**, but the code still names them `when`. In the core: the field `when` of `EventFields` (`core/src/event/when.rs`), of `Edited` (`event/scope.rs`), of `EventDraft`, `Event` and `Occurrence` (`event/mod.rs`, part of the core interface), `Loaded::recurring_when` (`event/mod.rs`), `ReadWhen` and `read_when` (`ical/read/mod.rs`), about 270 uses of `when` in all. In the window: `src/lib/when.ts` (`WhenFields`, `whenOf`, `whenOfSelection`, `whenAfterDrag`, `whenForShortcut`, `describeWhen`, `schemeWhenShown`) and the interface field `when` it reads.

- One rule for every case: a value of `EventTimes` is named `times` (or `<role>_times`, e.g. `recurring_times`), a value of `ShownTimes` `shown` (or `<role>_shown`); a type or function holding either takes the term it holds.
- The interface fields follow (`Event.times` → its `ShownTimes`, `EventDraft.times`, `Occurrence.times`, or the names the build settles with the user), the TypeScript types regenerated with `FREECAL_WRITE_TYPES=1 cargo test -p freecal-core`.
- The file names `event/when.rs` and `src/lib/when.ts` follow, or the ticket comment says why one keeps its name.
- Behaviour, the Local Store and what is written are unchanged.

Spec: none (vocabulary). ADRs 0007. Layout: "New terms"; the line of 231 in "By phase".

**Blocked by:** none

**Status:** needs-triage

**Effort:** M

- [ ] `grep -rnw when core/src src --include=*.rs --include=*.ts --include=*.svelte` finds no name for an Event's times, only the English word in comments and text
- [ ] The interface fields and the window's helpers carry the new names; the frontend tests pass unchanged in behaviour
- [ ] The layout plan names the renamed types and modules (`(changed in ticket 234: …)`)

## Comments

From the review of 231. Strongest con: a wide, purely mechanical rename across the core interface and the window that touches the same files as 232, 179 and the tickets after them, so it costs merge churn whenever it runs; left unscheduled for the user to place, best between two tickets rather than inside one.
