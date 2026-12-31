# 284: An Undo is tested between every two states of a UID

**What to build:** Ctrl+Z leaves every Event exactly as it was before, and the redo as it was after. Tests hold that one example at a time, and the reviews of 270 and 277 each found states nobody had thought of: an Exception given another recurrence ID, and an Undo that stopped FreeCal. One table test walks the states instead.

- **The states**, each a file with the UID `yoga`: a weekly series of 4 from 11 October 2026, with no Exception, the first, the second or both, and the same Exceptions without their series. With the starts and recurrence IDs:

  | Start | First | Second |
  |---|---|---|
  | `20261011T003000Z` | `20261025T003000Z` | `20261025T013000Z` |
  | Berlin `20261011T023000` | Berlin `20261025T023000` | Berlin `20261025T180000` |
  | floating `20261011T023000` | `20261025T023000` | `20261025T180000` |
  | all-day `20261011` | `20261025` | `20261018` |

  The two in UTC are in the hour Berlin's clock change repeats. Every Exception starts at `20261026T100000Z` and ends at `20261026T110000Z`, so that only recurrence IDs differ.
- **The test** (`core/tests/undo.rs`, beside `mod an_exceptions_event_entry`): for every two states, import the first, import the second with "update", Ctrl+Z, redo. After Ctrl+Z the current Entry Versions (Event Entry, recurrence ID, title, start, zone) equal those before the second import, after the redo those after it. A second import that changes nothing is passed over. It goes through all pairs and then lists every one that fails, not only the first.
- **What it finds today:** a trial on 2026-12-16 (with a fifth start, in New York; 1,225 pairs, all in seconds) passed every Undo and redo. 16 pairs failed before, in the import: a file with two Exceptions and without their series, into a Calendar whose series gives both one recurrence ID. `import::run` takes such Exceptions one by one (`Loaded::take_exception`), so the second ends the version the first began in the same Snapshot, the trigger against zero-length Entry Versions refuses it, and the whole import fails with an error. Nothing is written.
- **The import** (`core/src/import/mod.rs`, `core/src/event/mod.rs`): the Exceptions of one UID in a file without its series are taken together, so that `Loaded::pair` sees both and keeps one for the Occurrence, the latest, as it does for a server's (`latest`). - **The counts** (`Loaded::take` and `take_exception`, `ImportOutcome`): an import counts Exceptions, not Occurrences, so that no Exception is lost without a number (ADR 0021):
  - **removed**: each stored Exception deleted whose Occurrence the file has no Exception for. Two stored Exceptions that the imported series gives one Occurrence count 2 (today 1, and one of them none, as it gets no form in `pair`). This replaces 255's decision of 2026-12-05 to count Occurrences.
  - **left out** (new): each Exception that goes because another changes the same Occurrence, from the file (one not written) or from the Calendar (one deleted beside the one the file's replaces). The case found by the user: two Exceptions stored alone, with recurrence IDs at 00:30 and 01:30 UTC on 25 October, then an all-day series imported with Exceptions for that date.
  - An Exception in the file that replaces one in the Calendar counts as updated, as today.
- **The window** (`src/i18n/en.ts`, `src/lib/windowDialogs.svelte.ts`): the message after an import adds one sentence when left out isn't 0, as it does for `import.removed`: "1 event left out: another changes the same occurrence." / "{count} events left out: others change the same occurrences."

Read for it: `mod an_exceptions_event_entry` in `core/tests/undo.rs`, the import tests of `removed`, `run` and `ImportOutcome` in `import/mod.rs`, and `take`, `take_exception`, `pair`, `conformed_exceptions`, `write_paired` and `latest` in `event/mod.rs`. `history/undo.rs` only if a pair fails in the Undo. If that needs more than a small fix, take the pair out of the table with a comment naming a new ticket for it.

Spec: "Calendar History". ADRs 0020, 0021, 0022. Layout: "By phase", P2, 284.

**Blocked by:** 277

**Status:** done

**Effort:** M

- [x] The table test passes for every pair, and a failure names each pair that fails
- [x] An import of two Exceptions without their series, which the stored series gives one recurrence ID, keeps the one with the higher `SEQUENCE`, the first of equals, and counts the other left out
- [x] Two Exceptions stored alone that an imported series gives one Occurrence: with the series alone in the file, removed counts 2; with the series and Exceptions for both, one is updated and one left out
- [x] The same two beside a stored single Event that doesn't repeat: tested, and neither is lost silently
- [x] The message after an import shows "N events left out: …" through `t` when there are any, and nothing about it otherwise

## Comments

- 2026-12-16: From the retro on 277, the table test agreed with the user. Runs before 272, which switches the tests of the Undo off until 275: the table is then known to pass before the rewrite, and checks it after. Strongest con: it covers only the states listed, and only the import as the change.
- 2026-12-16 (with the user): the Exception left out gets a short sentence of its own. Weighed and dropped: counting it as "skipped", which means existing Events the user chose to keep. Strongest con: one more count and text for a rare case. 
- 2026-12-17 (with the user): approved, the wording "1 event left out: another changes the same occurrence." Weighed and dropped: "the file has another version of it", untrue when the other is in the Calendar. Strongest con: "left out" fits one from the file better than one deleted from the Calendar.
- 2026-12-17 (with the user): approved, removed and left out count Exceptions, not Occurrences, as the sentence says "events"; this replaces 255's decision of 2026-12-05. Part of 284, not a ticket of its own. Strongest con: 284 grows to M and may need most of a session's context.
- 2026-12-17: Started from commit 7a72b94.
- 2026-12-17 (implemented): decisions, for review:
  1. **A file's Exceptions alone for one Occurrence all reach the import**, revisions with one `RECURRENCE-ID` too: `assemble` no longer keeps the latest of them, `run` does, so each not written counts left out. Strongest con: an older revision of one Exception counts as "another", and the preview's "N new events" counts it.
  2. **Exceptions beside an Event that doesn't repeat in the same file become single Events in `run`**, once that Event is written, as beside a stored one, so that two the single Event gives one UID are kept to one and the other counted. Strongest con: the preview counts them under the file's UID, which may exist, not the UID each gets.
  3. **Added and updated count only the Exceptions alone written**; one left out counts only left out. Strongest con: added + updated + skipped no longer adds up to the preview's events where any is left out.
  4. **Box 3's "Exceptions for both"** is tested both ways: the all-day series with one Exception for the date (1 left out, the stored one) and with two whose recurrence IDs the series gives that date (2 left out, one from the file, one stored). Box 4 is tested both ways too: two Exceptions alone, then a single Event (2 removed), and a single Event, stored or in the same file, then the two (1 left out). Strongest con: a reading of the box's words, not the user's.
- 2026-12-17: the table test (`is_as_before_between_every_two_states`, `core/tests/undo.rs`) walks 28 states, 784 pairs, in about 13 s; before the change 10 failed, all in the second import, none in the Undo or redo. `history/undo.rs` is unchanged.
- 2026-12-17: rule "removed and left out count Exceptions": `Loaded::take` (each stored Exception deleted counts removed, or left out where the file has an Exception for its Occurrence; each of the file's not written counts left out), `Loaded::take_exceptions` (each of the file's not written), `run`'s branch for Exceptions beside an Event that doesn't repeat (each single Event not written, plus what `take` counts), `ImportOutcome`, the window's message. The Incoming Sync's `propagate_to_events` counts nothing, as it has no message: the server's whole UID replaces the stored one.
- 2026-12-17: new terms: **`ExceptionsLost`** (new term, code only), the removed and left out of one UID's import (`event/mod.rs`). ADR 0022's sentence on the import's result amended to count Exceptions and left out.
- Conformance Breaches: none.
- 2026-12-17 (with the user): decision 1 approved: a file's repeated copies of one Exception count left out.
- 2026-12-17 (with the user): decisions 3 and 4 approved: added and updated count only the Exceptions written, and the readings of boxes 3 and 4 as tested.
- 2026-12-17 (with the user): decision 2 replaced: beside an Event that doesn't repeat, which has no Occurrences, two Exceptions with different recurrence IDs are both kept. The single Event's UID (`split_uid`, through `ImportedEvent::single_beside`) is made of the recurrence ID in the form for one without a Recurring Event (UTC for a time with a zone; a date or a time without a zone as it is), not the form beside the Event; the reader (`conform_recurrence_ids`) gives that form too when the text's Event doesn't repeat. Only two with one recurrence ID compete, the latest kept and the other left out (decision 1). ADR 0022 amended. Weighed and dropped: the form beside the Event, which gave 00:30 and 01:30 UTC one UID beside 02:30 in Berlin and so lost one. Strongest con: one day written once as a date and once as a time, or one time with and without a zone, is two single Events, where the form beside the Event made it one.
- 2026-12-17: Review of 7a72b94..345c99b.
  - Fixed: beside an Event that doesn't repeat, an Exception's recurrence ID of another kind than the Event's start (a date beside a timed start) was no longer reported as breaking RFC 5545, since its form now keeps its kind; the reader (`conform_recurrence_ids`, `ical/read/mod.rs`) asks the start's kind for the check, tested in `an_exceptions_recurrence_id_of_another_kind_beside_a_single_event_is_reported`.
  - Fixed: comments made untrue: `ImportedEvent::recurrence_id` said its form is the one beside any Event of its UID in the text; `pair` said Exceptions whose form an earlier one took have none; the doc of `conform_recurrence_ids` said its check holds beside the Event that isn't an Exception (now true again, and says repeating or not).
  - Fixed: `Loaded::take_exceptions` returns `ExceptionsLost`, as `Loaded::take` does, rather than a bare count `run` put into left out; the `1 +` in `take`'s left out has a comment (the Event that isn't an Exception is always paired).
  - Declined: the writer (`schedule_of`, `ical/write/mod.rs`), the Undo (`in_one_form`, `history/undo.rs`) and `Loaded::schedule` still give a recurrence ID the form beside an Event that doesn't repeat, where the reader now doesn't (one rule for every case). No path reaches them with such an Exception today: the Store Check refuses it and the Incoming Sync ignores such resources. Carried to ticket 263, which first stores them, as a comment there. Strongest con: until 263, the rule is written in one place and the opposite in three.
  - Declined: Exceptions beside a stored Event that doesn't repeat count updated though each becomes a new single Event. Imported or updated is decided by whether the file's UID exists, for every Event of the import, as before 284 and as the preview counts. Strongest con: "updated" for an Event the Calendar didn't have.
  - Declined: `ImportOutcome::left_out` beside the writer's `LeftOut`; the wording is the user's. Strongest con: a search for "left out" finds two concepts.
  - Declined: `scope.rs` turns `conformed_exceptions`' form and `first` back into an optional form; its slots need only the first of each form. Strongest con: one call site converts back.
  - Declined: ADR 0022 and ADR 0019 say an Incoming Sync stores a resource with Exceptions beside an Event that doesn't repeat, while the code ignores it: ticket 263 builds that.
  - New terms (code only): **`recurring_start`** (new term), the Event Schedule of a UID's Event that isn't an Exception when it repeats (`ical/read/mod.rs`); **`take_exceptions`** (new term), renamed from `take_exception`; **`ExceptionsLost`** (new term) still awaits approval.
  - Conformance Breaches: none.
