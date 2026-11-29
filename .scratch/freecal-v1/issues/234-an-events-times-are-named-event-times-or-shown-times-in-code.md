# 234: An Event's times are named Event Times or Shown Times in code

**What to build:** follow-up to 231. `GLOSSARY.md` lists "When" as a word to avoid for **Event Times** and **Shown Times**, but the code still names them `when`. In the core: the field `when` of `EventFields` (`core/src/event/when.rs`), of `Edited` (`event/scope.rs`), of `EventDraft`, `Event` and `Occurrence` (`event/mod.rs`, part of the core interface), `Loaded::recurring_when` (`event/mod.rs`), `ReadWhen` and `read_when` (`ical/read/mod.rs`), about 270 uses of `when` in all. In the window: `src/lib/when.ts` (`WhenFields`, `whenOf`, `whenOfSelection`, `whenAfterDrag`, `whenForShortcut`, `describeWhen`, `schemeWhenShown`) and the interface field `when` it reads.

- One rule for every case: a name says the term of what it holds. A value of `EventTimes` is `times` (or `<role>_times`, e.g. `recurring_times`), a value of `ShownTimes` is `shown_times` (`shownTimes` in TypeScript, or `<role>_shown_times`); a type or function holding or making either takes that term (`ReadWhen` → `ReadTimes`, `read_when` → `read_times`, `WhenFields` → `ShownTimesFields`, `whenOf` → `shownTimesOf`, and so on).
- The interface fields follow: `Event`, `EventDraft` and `Occurrence` carry `shownTimes`; the TypeScript types are regenerated with `FREECAL_WRITE_TYPES=1 cargo test -p freecal-core`.
- The files follow: `core/src/event/when.rs` becomes `core/src/event/times.rs`, `src/lib/when.ts` becomes `src/lib/shownTimes.ts` (with its test file), moved with `git mv`.
- Behaviour, the Local Store and what is written are unchanged.

Spec: none (vocabulary). ADRs 0007. Layout: "New terms"; the line of 231 in "By phase".

**Blocked by:** none

**Status:** done

**Effort:** M

- [x] `event/times.rs` and `src/lib/shownTimes.ts` hold what `event/when.rs` and `src/lib/when.ts` held
- [x] `grep -rnw when core/src src --include=*.rs --include=*.ts --include=*.svelte` finds no name for an Event's times, only the English word in comments and text
- [x] The interface fields and the window's helpers carry the new names; the frontend tests pass unchanged in behaviour
- [x] The layout plan names the renamed types and modules (`(changed in ticket 234: …)`)

## Comments

From the review of 231. Strongest con: a wide, purely mechanical rename across the core interface and the window that touches the same files as 232, 179 and the tickets after them, so it costs merge churn whenever it runs; left unscheduled for the user to place, best between two tickets rather than inside one.

2026-11-29: decided with the user: a name says the term of what it holds, `times` for Event Times and `shown_times`/`shownTimes` for Shown Times, the interface fields included (strongest con, accepted: `event.shownTimes` is wordy in the window, which only sees Shown Times; `times` everywhere would give two concepts one name in the core, where they meet). The files are renamed too (strongest con, accepted: `git blame` loses the files' history across the move). Runs next, before 232, so that 232 and every ticket after it build on the new names (strongest con, accepted: it puts an M ticket in front of 179, which starts the critical path). Ready for an agent.

2026-11-29: Started from commit 90dae63.

Built: every name for an Event's times follows the rule. Event Times: `EventFields.times`, `Edited.times`, `ImportedEvent.times`, the Event Comparison's `Times.times`, `Loaded::recurring_times`, `ReadTimes`/`read_times`, `ManagedField::Times`, the CalDAV resource writer's `Group::Times`. Shown Times: `EventDraft`, `Event` and `Occurrence`'s `shown_times` (`shownTimes` in the window), the `reschedule_*` arguments, which the shell takes as `shownTimes` from `tauriCore.ts`. A value of `EventTimesText` is `times_text`. The window: `ShownTimesFields`, `shownTimesOf`, `shownTimesOfSelection`, `shownTimesAfterDrag`, `shownTimesForShortcut`, `describeShownTimes`, the grid's `extendedProps.shownTimes`. `event/when.rs` → `event/times.rs`, `src/lib/when.ts` → `src/lib/shownTimes.ts` (and its test), by `git mv`.

Decisions, for review:
- `schemeWhenShown` (`App.settings.test.ts`) keeps its name, though the ticket lists it: it is the colour scheme at the moment the window is shown, the English "when". Strongest con: a reader grepping for `When` finds it.
- The editor's form state, a `ShownTimesFields` once named `times`, is `shownTimesFields`, since under the rule `times` would say Event Times. `fieldsOf`, which makes it, keeps its name (no `when` in it). Strongest con: the template reads `shownTimesFields.startDate`, longer than before.
- Two locals that a rename would have shadowed got names of their own: the EXDATE times in the reader (`excluded`) and a time zone's wall times in the writer's `tree_zones` (`walls`).

New terms: none; the names follow the agreed rule.

Switched-off tests: none turned off or on.

Conformance Breaches: none (names only; the Local Store, the interface's behaviour and what is written are unchanged).

2026-11-29: the user approved the three decisions above.

2026-11-29: Review of 90dae63..290c648.
- Fixed: the doc comment on the Event Times read from a `VEVENT` (`ReadTimes`, `ical/read/mod.rs`) still said "When" and linked the gone `Zones::when`; it names Event Times and links `Zones::times`.
- Fixed: the comment on the test helper making an Occurrence (`occurrence`, `src/test/answers.ts`) named `fields.when`; it names `fields.shownTimes`.
- Fixed: two names the rule now rules out though the ticket's diff didn't touch them: the pair of `DTSTART`/`DTEND` lines in `core/tests/import.rs` is `time_lines`, not `times`; the EXDATE times in the CalDAV resource writer (`sync/caldav/resource/write.rs`) are `excluded`, as in the reader. Strongest con: lines outside the ticket's diff change.
- Fixed: `redesign-plan.md` (the tests that survive) and the open tickets 232 and 207 named `event/when.rs`, the `when` tests and `src/lib/when.ts`; they name the moved files. Done tickets keep their history. Strongest con: the layout line already says later tickets' `when` means the renamed ones, so this is belt and braces.
- Declined: the editor's dirty-check snapshot now keys its JSON `shownTimesFields` (`EventEditor.svelte`); it lives only in memory, nothing to do.
- Decisions for review: none. Follow-ups: none. New terms: none.

Conformance Breaches: none.
