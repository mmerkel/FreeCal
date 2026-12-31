# 281: An Undo names the Event Entry by its ID

**What to build:** An Undo or a redo brings back an Event Entry it knows, so it names it by its ID. Today it goes through the same operations as the user's creation and change (`SnapshotWriter::create` and `replace`, called by `write` in `history/undo.rs`), which find the row by the Combined Event Key. From 277 a creation always makes a new Exception, so the Undo needs its own way first (ADR 0020).

- **The Snapshot Writer** (`history/mod.rs`): an operation that makes content current for a given Event Entry, deleted or not, ending its current Entry Version if it has one (`SnapshotWriter::make_current`). It checks the Calendar's permissions as `create` does.
- **The Undo** (`history/undo.rs`): what it brings back carries its Event Entry's ID from the ended Entry Version to the write. An Undo of a move ends the new Event Entry and makes the old one current.
- **Not here:** the pairing by recurrence ID in the comparison, and `Loaded::in_form`, which goes with 277.

Spec: "Calendar History". ADRs 0020, 0023. Layout: "By phase", P2, 281.

**Blocked by:** 279

**Status:** done

**Effort:** M

- [x] An Undo of a deletion and the redo of a creation bring back the same Event Entry's ID, for a single Event, a Recurring Event and an Exception
- [x] An Undo of a move to another Calendar makes the old Event Entry current again
- [x] `history/undo.rs` no longer calls `SnapshotWriter::create`
- [x] The existing tests of the Undo pass unchanged

## Comments

- 2026-12-15 (with the user): from the discussion of 277.
- 2026-12-15 (with the user): approved, code only: `SnapshotWriter::make_current`.
- 2026-12-15 (implementation): Started from commit 32807511b854ac019061d643453a9ca8422f339d.
- 2026-12-15 (implementation): done. `SnapshotWriter::make_current` takes the Event Entry's ID and the fields; the Calendar and UID come from its row, so the two can't disagree. The Undo no longer calls `replace` either, as its changes also name the Event Entry by ID; what it only ends goes through `delete`.
  - **Decision, for review:** until 277 a recurrence ID is on the Event Entry's row, once per Calendar and UID, deleted ones included. Where the form an Undo leaves is already on another Event Entry's row, `make_current` gives the content to that one, as `replace` does, so in this one case the Undo doesn't bring back the ID it names. Strongest con: code that goes with 277, and a rare exception to this ticket's rule; without it that Undo would fail on the unique index.
  - **Decision, for review:** where an Undo combines what it brings back with a later change, the Event Entry current now keeps the content, not the one the taken-back Snapshot had. They differ only from 277 on. Strongest con: the ticket doesn't say it, and no test can reach it before 277.
  - **Fixed on the way:** an Exception whose time zone form changed, then deleted, came back as a new Event Entry when the change of form was taken back over the deletion; it now keeps its ID.
  - Tests: `core/tests/undo.rs`, `brings_back_the_same_event_entry`; unit tests of `make_current` in `history/mod.rs`. The existing tests of the Undo are unchanged.
  - New terms: none.
  - Conformance Breaches: none
- 2026-12-16 (with the user): both decisions approved, as 277 makes them obsolete. The first goes with the recurrence ID on the Event Entry's row. The second, corrected: from 277 on an Undo asks where another Exception took the Occurrence, so what it combines always belongs to one Event Entry, and there is none to choose.
- 2026-12-16: Review of 3280751..4bc908f. 4bc908f, on ADR 0019 and tickets 189 and 198, isn't this ticket's; only its wording was reviewed. The Spec axis found nothing.
  - **Fixed:** `make_current` checked only in debug builds that the Event Entry and its new content are both an Exception's or neither; in a release build the Recurring Event's content would have been stored as the Exception's without a word. It is an `assert_eq!` in every build now, with a test (`content_without_a_recurrence_id_is_not_made_current_for_an_exception`). The schema can't hold it until 277's trigger: neither the Entry Version's row nor the content's type says whose it is.
  - **Fixed:** the comment of `Write::order` (`history/undo.rs`) promised an order between all writes; only those that only delete go first, and it says why the others need none.
  - **Fixed:** `Write::current` is `Write::made_current`, as "current" in `make_current` is the Entry Version there is now; strongest con: another name for one field. A new comment's "version" is "Entry Version".
  - **Declined:** `make_current` repeats steps of `replace` (nothing written for equal content, end, choose the Event Entry, insert, record). 277 rewrites both and removes the choice they share; strongest con: until then a fix to one must be made in the other.
  - **Declined:** a test of one Undo that changes the form of several deleted Exceptions, and one of a Recurring Event with an Exception beside it; 277 removes the change of form and its boxes ask for a test with two Exceptions. Strongest con: until 277 only reading the code covers it.
  - **Decision, for review:** ADR 0019 (4bc908f) says of an Exception deleted and made again that "changes to different field groups are combined in a Server Event Merge, anything else is a Conflict". Taken literally that makes the same change on both sides a Conflict, and leaves out that changed times against another shown part are one (`GLOSSARY.md`, "Conflict"). Left as it is; proposed: "changes to different field groups are combined in a Server Event Merge, and a Conflict has a Conflict Event Entry for each of the two". Strongest con of changing it: "the usual rules apply" before it already says so.
  - New terms, code only: `Store::key_of_event_entry` (new term), the Combined Event Key of an Event Entry named by its ID, deleted or not; `Write::ended` (new term), the key of the Event one write of an Undo deletes; `Write::made_current` (new term), the Event Entry and the content one write of an Undo makes current.
  - Conformance Breaches: none
- 2026-12-16 (with the user): the wording of ADR 0019 approved and changed, saying also that the usual rules already cover the case and the rest only makes them precise.
