# 321: No Recurring Event is read whole

**What to build:** From the review of 315. An Occurrence Identity without a recurrence ID has meant two things, told apart only by what is stored: an Event Entry that is itself one Occurrence (a single Event or an Exception), or a Recurring Event opened whole. ADR 0020 ("No Recurring Event is opened whole") drops the second. Nothing needs it: the grid hands out an Occurrence of the rule always with its recurrence ID, and every change to a whole series (delete all, a scoped edit, the Scope Prompt's counts) starts from an Occurrence and the scope chosen. The core still answers it, in a different way at each way in:

- `Core::occurrence_details` opens a Recurring Event by its ID alone, with its own fields and the kind Recurring Event (`Opened::load_details`, `core/src/event/mod.rs`).
- The changes and counts in a scope refuse it as `OccurrenceNotFound`, "the event no longer has that date" (`Opened::occurrence_of`).
- `Core::delete_event` deletes the series.
- `edit_event` panics (315), by two checks of its own.

The window reaches the first. The details are read again by the Selection Key after each change, and closing the editor reopens them by it (`WindowDialogs.cancelEditing`, `src/lib/windowDialogs.svelte.ts`). If a sync made the open single Event repeat meanwhile, the details open the Recurring Event whole, and an edit then asks the Scope Prompt, whose counts refuse it as a date that is gone.

Three parts, decided with the user on 2026-12-26:

- **One meaning for an identity without a recurrence ID:** an Event Entry that is itself one Occurrence, a single Event or an Exception of either kind. A Recurring Event's ID alone names no Occurrence. The details refuse it as `OccurrenceNotFound`, so open details close when their single Event starts repeating, as they already do when an Occurrence of the rule's Event stops repeating, without a message, as on deletion. No identity is read as an alias of another; the details keep following an Exception made or removed at a recurrence ID, as now. The first `OccurrenceDetails` sample (`core/src/typescript.rs`) is a Recurring Event read whole; it becomes an Occurrence of the rule. The window tests built on it (`sampleEvent`, such as "an edit of a Recurring Event asks the Scope Prompt, even by its ID alone" in `src/lib/windowDialogs.test.ts`) and the fixture `event()` in `src/test/answers.ts` follow.
- **Event Kind becomes Occurrence Kind:** `EventKind` → `OccurrenceKind`, its values single, Occurrence of the rule (`OfTheRule`, serialized `ofTheRule`, formerly Recurring Event) and Exception. The window's literals and `GLOSSARY.md`'s entry follow; done tickets stay as written. Land it first, on its own green point.
- **One check for every reference a change hands back:** only an identity stands alone, in the details' read; every change and count hands back an Occurrence Reference, which never means anything but what was read at its Snapshot. One helper judges it there, building on `Opened::find_as_read` (`core/src/event/mod.rs`), which today compares the identity's parts but not the kind:
  - the identity names an Occurrence at the reference's Snapshot, of the Occurrence Kind the reference carries, and the way in takes that kind (a change alone: single; a scoped change, its count and `delete_occurrence`: Occurrence of the rule or Exception; `delete_event`: any): as read, changed since or deleted since, as now;
  - a Snapshot the Local Store can't tell the Event at (past the History Horizon, newer than the newest made): refused as now (`Meanwhile::Unknown`), as the Snapshot is untrusted;
  - anything else is a call the window never makes: a bug that panics with a fixed text inside the Database Transaction (ADR 0021, "A call the window never makes"). `edit_event`'s two panics from 315 become this rule.

  Every change and count goes through it, so no way in judges a reference on its own.

**The words:** no doc, test name or glossary entry names a Recurring Event opened or read whole: the docs of `OccurrenceIdentity`, `OccurrenceIdentity::of_event` and `OccurrenceDetails` (generated into `src/core/types.generated.ts`), the test `a_recurring_event_opened_whole_has_its_own_times` (`core/tests/recurrence_scopes.rs`), and `GLOSSARY.md`'s Occurrence Identity ("… or a Recurring Event opened whole"), Occurrence Reference (it is judged at its Snapshot, kind included) and Stale Edit ("an Event opened whole is its own Event Entry alone"), worded with the user.

Spec: "Creating and editing Events". ADRs 0020, 0021. Layout: "By phase", 321.

**Blocked by:** 315

**Status:** ready-for-agent

**Effort:** M

- [ ] `EventKind` is `OccurrenceKind`, with `OfTheRule` for an Occurrence of the rule, in the core, the window and `GLOSSARY.md`
- [ ] The details of a Recurring Event by its ID alone are refused as `OccurrenceNotFound`, writing nothing (a test through the core interface); the window closes them (a window test); the samples and window tests follow
- [ ] One check judges every reference a change or count hands back at its Snapshot, kind included; a reference no read gave panics, a Snapshot that can't be told is refused as now (tests through the core interface for each way in, the panic by `panic_message`); `edit_event`'s own checks go
- [ ] No doc, test name or `GLOSSARY.md` entry names a Recurring Event opened or read whole

## Comments

2026-12-26: From the review of 315. Strongest con: the core gets stricter about calls the window no longer makes, which costs sample and test churn, and the check works out the Occurrence Kind at the read on every change, loading the Recurring Event's rule at that Snapshot where the change wouldn't; a window test that builds a reference with the wrong kind now stops instead of being refused.

2026-12-26 (rewritten with the user): an identity without a recurrence ID has one meaning; open details close when their Event switches between single and repeating, silently, as on deletion ("fine for now"). An alias (the ID alone of a Recurring Event as its first Occurrence) was weighed and rejected: it reads one form two ways and must follow an Exception at the start. Putting the whole kind into the identity was rejected too: an Exception that becomes single-kind would close its details. Approved by the user: the rename Event Kind → **Occurrence Kind** (glossary), its value **Occurrence of the rule** (`OfTheRule`, code only, after the glossary term); the reference check in this ticket, sized to stay under about 130k tokens.

2026-12-26 (build): Started from commit e71ddb1.
