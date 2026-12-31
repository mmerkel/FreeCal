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

**Status:** done

**Effort:** M

- [x] `EventKind` is `OccurrenceKind`, with `OfTheRule` for an Occurrence of the rule, in the core, the window and `GLOSSARY.md`
- [x] The details of a Recurring Event by its ID alone are refused as `OccurrenceNotFound`, writing nothing (a test through the core interface); the window closes them (a window test); the samples and window tests follow
- [x] One check judges every reference a change or count hands back at its Snapshot, kind included; a reference no read gave panics, a Snapshot that can't be told is refused as now (tests through the core interface for each way in, the panic by `panic_message`); `edit_event`'s own checks go
- [x] No doc, test name or `GLOSSARY.md` entry names a Recurring Event opened or read whole

## Comments

2026-12-26: From the review of 315. Strongest con: the core gets stricter about calls the window no longer makes, which costs sample and test churn, and the check works out the Occurrence Kind at the read on every change, loading the Recurring Event's rule at that Snapshot where the change wouldn't; a window test that builds a reference with the wrong kind now stops instead of being refused.

2026-12-26 (rewritten with the user): an identity without a recurrence ID has one meaning; open details close when their Event switches between single and repeating, silently, as on deletion ("fine for now"). An alias (the ID alone of a Recurring Event as its first Occurrence) was weighed and rejected: it reads one form two ways and must follow an Exception at the start. Putting the whole kind into the identity was rejected too: an Exception that becomes single-kind would close its details. Approved by the user: the rename Event Kind → **Occurrence Kind** (glossary), its value **Occurrence of the rule** (`OfTheRule`, code only, after the glossary term); the reference check in this ticket, sized to stay under about 130k tokens.

2026-12-26 (build): Started from commit e71ddb1.

2026-12-26 (build, done): Decisions, for review:
1. **Decision, for review:** the details, and the check with them (`Opened::named`, `core/src/event/mod.rs`), follow an Exception that changed the Occurrence by its original start, also one stored in another form, as the grid does, so the details never give a reference the check stops at. Strongest con: wider than "as now", which followed only an Exception at the exact recurrence ID.
2. **Decision, for review:** the delete of one Occurrence (`Loaded::cancel`) deletes the Exception that changed it by its original start too, for the same reason. Strongest con: a change of behaviour for an Exception stored in another form, with no test of its own.
3. **Decision, for review:** the one check (`Opened::find_as_read`) takes the reference's identity and kind (`Handed`) with the Snapshot read apart: a change's from the Snapshot Writer (`SnapshotWriter::read`, layout plan 303), a count's from the reference. Strongest con: a change's Snapshot goes two ways, the reference and the Snapshot Writer, which hold the same one.
4. **Decision, for review:** the counts keep `Option`, though their `None` (a single-kind Exception) is now stopped by the check first. Strongest con: a case in the core interface nothing reaches; a follow-up could drop it with the window's handling.
5. **Decision, for review:** tests that changed a single-kind Exception in a scope, counted it, or changed an Exception of the kind Exception alone now take the window's way in: `edit_event`/`delete_event` for the kind single, `ScopeChoice::This` for an Exception; "a Stale Edit of an Exception alone is compared too" now uses an imported single-kind Exception. Strongest con: an Exception of the kind Exception changed alone ("this event") compares no Field Groups, so no test covers a combined Stale Edit there.
6. **Decision, for review:** a drop on an Event read as single that is an Exception now (decision of 271's review) is a Stale Edit by the grid's read: refused as changed, then moved alone with "Save mine anyway". Strongest con: before, the test moved it without asking, by a reference read again.

Built: `OccurrenceKind` (green point 0d1cae4); the details refuse a Recurring Event's ID alone as `OccurrenceNotFound` (`the_details_of_a_recurring_event_by_its_id_alone_are_refused`, and in `an_identity_whose_recurrence_id_does_not_fit_its_event_names_no_occurrence`); the window closes such details showing nothing ("details of a single Event close, showing nothing, once it repeats"); the first `OccurrenceDetails` sample is an Occurrence of the rule, the window fixture `event()` gives a Recurring Event an Occurrence's identity; one check for every change and count, panicking with "a bug: a change was handed an Occurrence Reference no read gave" (tests through each way in: `a_kind_other_than_the_read_gave_is_a_bug` for all eight, `an_exception_in_a_series_handed_to_a_change_alone_is_a_bug`, `a_recurring_event_handed_whole_is_a_bug_as_read_now_changed_or_deleted`, `an_occurrence_of_a_rule_handed_as_an_event_is_a_bug`, `deleting_the_whole_event_by_an_identity_that_names_no_occurrence_is_a_bug`, the counts of the kind single in `an_edit_asks_the_scope_prompt_exactly_where_the_occurrence_kind_does`); `edit_event`'s two 315 panics go; the test helpers `details`/`reference` open a Recurring Event by its first Occurrence, as the window does; references of deleted Events are those read before the delete (`unread` goes). Docs and `GLOSSARY.md` (Occurrence Identity, Occurrence Reference, Stale Edit) reworded.

New terms (code only): `Handed` (the identity and kind a change was handed), `TakenKinds` (`Single`, `InASeries`, `Any`: the kinds a way in takes), `Named` (`Itself`, `OfTheRule`, `Changed`, `Nothing`: what an identity names among an Event's entries), `Opened::among`, `Opened::named`, `Opened::kind_named`; in the tests, `NO_READ_GAVE` and `assert_no_read_gave`.

Switched-off tests: none turned off, none waited on 321. Layout plan: the 321 line carries the `(changed in ticket 321: …)` note.

Conformance Breaches: none.

2026-12-26: Review of e71ddb1..52f5d48.
- Fixed (decisions 1 and 2 taken back; hard, ADR 0022 "Compared as text"): the details, the one check (`Opened::named`) and the delete of one Occurrence (`Loaded::cancel`) followed an Exception by its original start, "also one stored in another form", while the as-read comparison (`OccurrenceParts::of`, `Opened::is_as_read`) compared recurrence IDs as text, so a delete could take an Exception it never read. The Store Check holds each recurrence ID in its one form (`recurrence_id_form`), so no such Exception is stored: a test that stored one stopped at the Store Check. Both compare as text again, as before 321; every test stays green. Strongest con: the details and the grid find an Exception two ways again (text, original start), which agree only because the Store Check holds the one form.
- Fixed (hard, ADR 0021 "a fixed text naming the call"): the panic named no call and called the counts "a change". `Handed` now carries the `Core` method's name (`Handed::call`), and the text is "a bug: <call> was handed an Occurrence Reference no read gave"; the tests check each call's text (`no_read_gave(call)`, `assert_no_read_gave(harness, core, call, …)`). Strongest con: eight texts for one rule, and a name to keep in step with the method by hand.
- Fixed (missing test): a reference of the kind single as read, handed to each change and count in a series (`a_single_event_handed_to_a_change_in_a_series_is_a_bug`, `core/tests/stale_reads.rs`). It passed at once.
- Fixed (comment untrue): `event::exception_counts` took the whole reference inside the core, against `OccurrenceReference`'s doc; it now takes `Handed` and the Snapshot, as the changes do.
- Fixed (duplicated code): two tests in `stale_reads.rs` built `assert_no_read_gave` inline; they call it.
- Fixed (names): `TakenKinds::take` → `takes`; the test helper `opened` → `details_or_first_occurrence`, its doc saying it is a test's shorthand, not a reading of the core; `whole` → `alone` (`store/mod.rs` test); `a_recurring_event_handed_whole_is_a_bug_…` → `a_recurring_event_by_its_id_alone_is_a_bug_…`.
- Fixed (fixture): `event()` (`src/test/answers.ts`) took the kind from `repeat` apart from the identity, so a test could build `ofTheRule` beside an ID alone; the kind now follows the identity unless the test gives it.
- Fixed (comments untrue, by concept): `asksScope`, `openDetails` and `save` (`src/lib/windowDialogs.svelte.ts`), `occurrenceDetails` (`src/core/CoreApi.ts`), `ongone` (`src/lib/windowModel.svelte.ts`), a comment in `stale_reads.rs`; the layout plan's Selection Key section and 294's line carry `(changed in ticket 321: …)`; the 321 line no longer describes decisions 1 and 2; 310 and decision 14 of `later/undo-and-conflicts-decisions.md` point at `Loaded::kind_of_exception`; 291 and 294 get a comment that the kind is checked, no longer ignored on input.
- Rules from the changed meaning (an identity without a recurrence ID): `load_details` and `find_as_read` by `Opened::named`; the grid gives a Recurring Event only identities with a recurrence ID (`event::occurrences`); `event_history` and `original_server_data` take an `EventEntryId`, not an identity; import and sync take none; the window's Selection Key and `marks` follow (`windowModel.test.ts` keeps a test that marks nothing for a Recurring Event's ID alone, as a guard).
- Declined: an identity whose Event Entry the Local Store doesn't know is `EventNotFound`, not a panic. An ID never given can't be told from one whose Event Entry is gone, and the ID is untrusted. Strongest con: an ID no read gave is refused rather than stopping FreeCal.
- Declined: the test helper `details(core, id)` still opens a Recurring Event by its first Occurrence (113 calls); renamed and documented instead. Strongest con: a test can still read as if a series were opened by its ID.
- Declined: `Handed` beside the Snapshot read is a Data Clump; decision 3 stays for review.
- Declined: `'error.occurrenceNotFound'`, "the event no longer has that date" (`src/i18n/en.ts`): the details close without it, and a change reaches it only by the refusals 322 removes.
- Follow-up: 322, A change acts on what the check found: `Target::of` and `Loaded::reshape` (`event/scope.rs`) still refuse with `OccurrenceNotFound` in branches the check makes unreachable, two `unreachable!`/`expect` hold the same, and the counts' `Option` (decision 4) is never `None`. Strongest con: churn on the change paths just before 306, 311 and 301.
- Decisions 1 and 2 are taken back (above); decisions 3 to 6 stay for review.
- New terms (code only, besides the build's): `Handed::call`, `no_read_gave` (replaces `NO_READ_GAVE`), `details_or_first_occurrence`, `Change::call`, `whole_call` (tests). The phrase "a reference no read gave" (in `GLOSSARY.md`'s Occurrence Reference and the docs) stays a phrase in that entry, not a term of its own.

Conformance Breaches: none.
