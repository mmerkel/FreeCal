# 321: No Recurring Event is read whole

**What to build:** From the review of 315. Since 315 no window path opens a Recurring Event by its ID alone (ADR 0020, "No Recurring Event is opened whole"), and `edit_event` and `reschedule_event` refuse one as a bug (`CoreError::Bug`). The core still answers such a read and gives other answers to the same mistake elsewhere; this ticket gives the rule one form across the core interface.

- **The read:** `Core::occurrence_details` (`core/src/lib.rs`, through `Opened::load_details` in `core/src/event/mod.rs`) refuses a Recurring Event by its ID alone as `CoreError::Bug`, as `edit_event` does. The first `OccurrenceDetails` sample (`core/src/typescript.rs`), a Recurring Event opened whole, becomes an Occurrence of its rule or a single Event, and the window tests that use it as `sampleEvent` (`src/lib/windowDialogs.test.ts` and others) follow; the fixture `event()` in `src/test/answers.ts` no longer gives a Recurring Event "opened whole by a new ID".
- **The changes in a scope:** `Opened::occurrence_of` (`core/src/event/mod.rs`) gives `CoreError::Bug`, not `OccurrenceNotFound`, for an identity without a recurrence ID that names a Recurring Event or a single Event (a call the window never makes, as `asksScope` sends those to `editEvent`). An identity with a recurrence ID whose Event no longer repeats stays `OccurrenceNotFound`, a read gone stale. The docs of `Core::delete_occurrence` and the counts follow.
- **`Core::delete_event`** of a Recurring Event by its ID alone: decide at triage whether it stays (the ADR names only editing and rescheduling) or is refused as the edit is.
- **The words:** the Occurrence Identity doc (`OccurrenceIdentity`, `core/src/event/mod.rs`, generated into `src/core/types.generated.ts`), `OccurrenceDetails`'s doc, `OccurrenceIdentity::of_event`'s doc and the test `a_recurring_event_opened_whole_has_its_own_times` (`core/tests/recurrence_scopes.rs`) stop naming a Recurring Event opened whole; `GLOSSARY.md`'s Occurrence Identity ("… or a Recurring Event opened whole") and Stale Edit ("an Event opened whole is its own Event Entry alone") with them, with the user.

Spec: "Creating and editing Events". ADRs 0020, 0021. Layout: "By phase", 321.

**Blocked by:** 315

**Status:** needs-triage

**Effort:** S

- [ ] `occurrence_details` refuses a Recurring Event by its ID alone as a bug, writing nothing (a test through the core interface); the samples and window tests follow
- [ ] `occurrence_of` refuses an identity without a recurrence ID that names a Recurring Event or a single Event as a bug; one whose Event no longer repeats stays `OccurrenceNotFound` (tests through the core interface)
- [ ] `delete_event`'s case decided and built
- [ ] No doc, test name or `GLOSSARY.md` entry names a Recurring Event opened or read whole

## Comments

2026-12-26: From the review of 315. Strongest con: the core gets stricter about calls the window no longer makes, which costs sample and test churn for no change the user sees; until then the docs above describe a read the core still answers, so they are true but name a path nothing takes.
