# 302: A Stale Edit is combined, or asked about

**What to build:** From the grilling of 298 (with the user, 2026-12-22). A Stale Edit, a change handed an Occurrence Reference whose Occurrence Version is no longer current, is no longer refused whole (`CoreError::ChangedSinceRead`, 294 to 296): the core compares it by the Field Groups with the comparison Undo uses (`compare_event`, `core/src/comparison/mod.rs:215`), with the Occurrence Version as the base, the change as "ours" and the current versions as "theirs" (ADR 0019, "A Stale Edit is no Conflict"). It is never a Conflict and stores nothing beside the Snapshot it writes.

- **Three outcomes** for an edit, a reschedule or a move (`edit_event`, `reschedule_event`, 294):
  - **Combined:** the later change touched other groups. The combination is saved as a Snapshot of the user's own, as any edit, and the answer names the Field Groups the later change touched, for 291's toast.
  - **Refused, with the clashing Field Groups:** both changed the same group (by ADR 0020's rule, the times clashing with any group). Nothing is written. `ChangedSinceRead` carries the groups, for 291's Editor Notice.
  - **Refused, deleted meanwhile** (Q29): the Event, or the Occurrence, is gone. Nothing is written.
- **Save mine anyway (Q26 a):** the same call with the reference first read and a choice to win. It wins by the Field Groups (300); after "deleted meanwhile" it creates the Event again from the change, in the Calendar the change names (the read one unless the user moved it too), with a new Event Entry. Where the versions changed again since that reference, it is still the same comparison, so a newer change to other groups stays.
- **Deletes and counts** (295): a delete of an Event changed meanwhile is a clash with any group, refused as today with what changed; a count is read again. A delete of one already deleted is refused "deleted meanwhile". No "win" for a delete: the window asks again on the current state (301).
- **A wider scope** (296): the Event Fingerprint is the base of "this and following" and "all events"; a change to them where the fingerprint differs is compared per Occurrence by the same rule, with the Entry Versions the counts were made on. Where that isn't possible without the old Entry Versions at hand, it stays refused as in 296, and the report says so (decide while building; ask if it grows the ticket past one layer).
- **The interface:** the answer type of the change calls gains "combined, with the groups", `ChangedSinceRead` the clashing groups or "deleted"; regenerate the TypeScript types (`FREECAL_WRITE_TYPES=1 cargo test -p freecal-core`) and give the fake core its answers.

Spec: US-156; "Core application interface". ADRs 0019 ("A Stale Edit is no Conflict"), 0020 ("Where both changed"), 0021. Layout: "By phase", 302.

**Blocked by:** 296, 300

**Status:** done

**Effort:** M

- [x] A Stale Edit touching other groups than the later change is saved combined, and the answer names the later change's groups (tests through the core interface)
- [x] One touching the same group is refused with the clashing groups and writes nothing
- [x] One on an Event deleted meanwhile is refused "deleted meanwhile"; "win" creates it again from the change
- [x] "Win" keeps the later change's other groups (300's rule)
- [x] Deletes and counts on a stale read are refused as before, with what changed
- [x] The types regenerated and the fake core answering each outcome
- [x] The questions above decided and recorded here

## Comments

Started from commit 9635312.

Stopped after orienting (2026-12-22): the orientation filled most of the context budget, so no code was written and nothing is committed but this comment. The decisions and the design below are for the next `/implement-redesign 302`.

Decision, for review: **only a change to an Event as it is alone gets compared**, meaning a single Event, or an Exception opened alone, through `edit_event` and `reschedule_event`, including a move to another Calendar. A Recurring Event opened whole and the scoped changes (`edit_occurrence`, `reschedule_occurrence`, all three scopes) stay refused as in 294 to 296. A whole Recurring Event or a wider scope needs the Event Fingerprint. That is a hash (`CurrentVersions::fingerprint`, `core/src/store/mod.rs`), so the old Entry Versions of the Exceptions aren't at hand, and the ticket allows this. "This" scope stays refused too: its base is the Recurring Event's version plus an Occurrence the rule gives, which makes it a comparison of the whole UID. Strongest con: a series edit made while a sync changed another group still gets refused, not combined. 291's Editor Notice offers "Save mine anyway" there too, and that wins whole on the current state.

Decision, for review: **the refusal names the Field Groups in one type for every case.** `CoreError::ChangedSinceRead` (and `ErrorCode::ChangedSinceRead`) carries a `Meanwhile`, either `Changed { groups }` or `Deleted`. When compared, the groups are the clashing ones: those both sides changed, plus Times and the shown groups where one side changed the times and the other a shown group. When refused without a comparison (the cases above, deletes, counts), the groups are those the later change touched on the read Occurrence (its Occurrence Version against the current one). They can be empty when only other Event Entries of the Event changed, which shows up only through the fingerprint. Strongest con: an empty list means "something else in the series changed". The window has to say that in words rather than read it from a variant.

Decision, for review: **`FieldGroup` becomes the public type** (`core/src/comparison/mod.rs`, Serialize + TS, camelCase), not a second enum beside `ShownGroup`. Strongest con: the window gets a group, `unimplemented`, that it can't name yet. It doesn't happen before 186, because the rows hold no Unimplemented Fields until then.

Decision, for review: **"win" after "deleted meanwhile"** recreates the Event from the change as an Event of its own with a new UID (`new_uid()`), in the Calendar the change names, else the read Entry Version's (changed while building, approved below). That's no recurrence ID, as a move of an Exception to another Calendar does it (`alone`, `core/src/event/scope.rs`). Strongest con: an Exception deleted by an Undo, whose Occurrence the rule gives again, comes back as a second Event beside that Occurrence. The alternative is to create it again as an Exception in its UID when its Recurring Event is current. That costs one more branch.

New terms (code only):
- **`Meanwhile`**: what changed since a read, either the Field Groups or a deletion.
- **`StaleChoice`**: `Refuse | SaveMine`, the choice a change hands with its reference.
- **`SavedEdit`**: the answer of `edit_event` and `reschedule_event`, holding `event` (the Event Entry ID afterwards) and `combined_with` (the Field Groups the later change touched; empty when nothing changed meanwhile).

Design for the build (seams named in the layout plan's 294 and 300 entries):
1. Store reader `entry_version_of(version: &OccurrenceVersion, entry: EventEntryId) -> Result<Option<UidEvent>>` (`core/src/store/sql/mod.rs`, next to `current_version_of` :1160). It reads `version.exception`, otherwise `version.event`, from `entry_version JOIN event_entry` by row ID, with `event_fields_of("entry_version")`. It answers none where the row isn't `entry`'s, because the reference is untrusted. `SnapshotWriter` reaches it through its Database Transaction.
2. In `event::edit_event` (`core/src/event/scope.rs:407`), in place of `Opened::load_as_read` on the alone paths: when stale, build `Changing` from the base fields and `loaded` from the current UID. In `alone`, after `changes.applied(...)` and the repeat step, compare `fields` with `compare_event(base, ours, theirs, Report | Win(Ours))`, using single-key `UidVersions` built from `row_content`-style contents (`history/mod.rs:43`). `Ours`/`Combined` gets written over the current Entry Version. `Theirs`/`Agreed`/`Unchanged` writes nothing new beyond what the comparison keeps. `Conflict` gets `ChangedSinceRead(Changed { clashing })`, with nothing written. "Deleted meanwhile" is `calendar_and_uid_of` finding the Event Entry while its UID has no current version of it.
3. `comparison`: `clashing_groups(base, ours, theirs)`, built from `EntryVersionContent::changed_groups`.
4. Interface: `Core::edit_event` and `Core::reschedule_event` (`core/src/lib.rs:897`, :911) take a `StaleChoice` and answer `SavedEdit`. The same goes for the commands in `src-tauri/src/main.rs:390`, :401, `src/core/CoreApi.ts:159`, :169, `src/core/tauriCore.ts:49`, and the fake core (`src/test/fakeCore.ts:125`). Samples for `SavedEdit`, `Meanwhile`, `StaleChoice` and `FieldGroup` go in `core/src/typescript.rs`. Then `FREECAL_WRITE_TYPES=1 cargo test -p freecal-core`.
5. Tests through the core interface, one for each open box. Existing tests that expect a plain `ChangedSinceRead` from a stale `edit_event` on a single Event get rewritten to the new outcomes (`grep -rn ChangedSinceRead core/tests`).

Left: every box but the last.

Resumed from commit cbfb248.

Built (2026-12-22): the design above, with these departures. Step 1 became `Source::versions_read(version) -> Option<VersionsRead>` (`store/sql/mod.rs`), reading both Entry Versions the Occurrence Version names, since the comparison needs the Recurring Event's read part for an Exception too. `Opened::find_as_read` (`event/mod.rs`) answers an `AsRead`, and `load_as_read` is built on it, so every change, scoped ones and deletes included, names what changed. Tests: `core/tests/stale_edits.rs`, one or more per box; the tests that expected `EventNotFound` for a change to a deleted Event now expect "deleted meanwhile" (`events.rs`, `event_ids.rs`, `stale_reads.rs`). The window passes `'refuse'` until 291 and 301 ask.

Decided (approved by the user, 2026-12-22): **the Calendar of an Event made again** is the one the change names, which is the read one unless the user moved it too, not always the read one: "save mine" saves the editor's Calendar choice like its other fields, by the one rule every edit has. The ticket's wording above is changed to match.

Decision, for review: **"Save mine anyway" for a Recurring Event opened whole and deleted meanwhile stays refused as deleted**, since a series made again from the change alone would lose its Exceptions. An Exception made again drops the draft's repeat and becomes a single Event. Strongest con: the user has no way to save that edit; the window has to offer only "take the current version".

Decision, for review: **refused without a comparison, an Occurrence present on only one side counts as Times** (an Exception made or removed at the read Occurrence moves it, or may). Strongest con: an Exception made for a title change alone is reported as Times too.

Decision, for review: **a read Entry Version no longer kept, or not of the Event's Calendar and UID** (the reference is untrusted), and a fingerprint refusal are refused with no groups (`Meanwhile::Changed { groups: [] }`). Strongest con: an empty list conflates "something else in the series changed" with "can't tell"; the window words both alike.

Decision, for review: **a stale reschedule combines only with a later change to Unimplemented Fields**, by ADR 0020's rule that the times clash with every shown group; until 186 a stale move is always refused, or saved with "save mine". Strongest con: a drag of an Event whose location just synced asks the user.

New terms (code only), beside the three above:
- **`AsRead`**: an Occurrence as a change finds it against its read, `Current`, `Changed` or `Deleted`.
- **`VersionsRead`**: the Entry Versions an Occurrence Version names, read back.
- **`Stale`**: a Stale Edit's base, current versions and choice, comparing the applied change.

Approved by the user (2026-12-22): the six code-only terms above, `Meanwhile`, `StaleChoice`, `SavedEdit`, `AsRead`, `VersionsRead` and `Stale`.

Conformance Breaches: none

**2026-12-22, the grilling after the build (with the user):** a read will name the Snapshot it was made at, replacing the Occurrence Version and the Event Fingerprint: tickets 303 (the reference), 304 (the fingerprint), 305 (a whole Recurring Event compared), 306 (the scopes compared). So:
- Superseded by 305: "save mine anyway" for a Recurring Event opened whole and deleted meanwhile stays refused (the series half of the decision above). Its Exception half stays for review.
- Superseded by 303 and 304: the empty groups for a read Entry Version no longer kept, not of the Event's Calendar and UID, or refused by the fingerprint (`Meanwhile::Unknown` and the touched groups over the whole UID replace them).
- Superseded by 305 and 306: only a change to an Event alone is compared.
- The review of 302 checks the comparison, its outcomes and "save mine", and doesn't fix what 303 replaces (the Occurrence Version, `VersionsRead`, `find_as_read`'s reading of the versions, the fingerprint refusals).

**2026-12-25, the open decisions against the Undo and Divergence decisions** (`.scratch/freecal/later/undo-and-conflicts-decisions.md`, batch D5; tickets 307 to 315 written the same day). Each "Decision, for review" above:
- **Only a change to an Event alone is compared:** superseded by decision 31 / ticket 315 (no Recurring Event is opened whole, so 305 is `wontfix`) and decision 17 / ticket 306 (a scoped change is compared through the Divergence call, 311).
- **The refusal names the Field Groups in one type (`Meanwhile`):** still to review, the type and its `Deleted` case. Its rule for the groups is superseded: the times clashing with every shown group by decision 5 / ticket 307, the groups touched where refused without a comparison by decision 17 / tickets 306 and 311 (every Stale Edit is compared, and the dialog's rows name what differs).
- **`FieldGroup` becomes the public type:** still to review. Ticket 307 changes its members (the times become the duration group; the start, its time zone and all-day join the Occurrence part).
- **"Win" after "deleted meanwhile" makes a new UID:** superseded by decision 8 / ticket 309 (a change chosen over a deletion keeps its UID; `created_again` goes). "Win" itself, `StaleChoice`, goes with ticket 311, its "Save mine anyway" replaced by the Field Group Comparison's rows.
- **"Save mine" for a Recurring Event opened whole and deleted meanwhile; an Exception made again becomes a single Event:** the series half superseded by decision 31 / ticket 315, the Exception half by decision 8 / ticket 309 (it comes back as an Exception in its UID).
- **Refused without a comparison, an Occurrence present on one side counts as Times:** superseded by decisions 10 and 17 / tickets 308 and 306 (an Exception made or removed is compared at its Occurrence, level 3 of the merge; nothing stale is refused without a comparison).
- **No groups for a read no longer kept or not of the Event, or refused by the fingerprint:** superseded by 303 and 304 (recorded 2026-12-22); a read Snapshot no longer kept becomes a Two-Way Comparison by decision 3 / ticket 311.
- **A stale reschedule combines only with Unimplemented Fields:** superseded by decision 5 / ticket 307 (only the same Field Group clashes).

So the review of 302 (`/code-review-redesign 302`) covers what survives: `Meanwhile`, `FieldGroup` public, and the comparison's outcomes (combined, clashing, deleted meanwhile) as 311 will build on them. It doesn't fix what 303, 307, 309 and 311 replace.

2026-12-25: Review of 9635312..fc060ea (the code is all in 6638652; the later commits touch docs only). Reviewed what survives: `Meanwhile`, `FieldGroup` public, the comparison's outcomes.
- Fixed: a change refused "deleted meanwhile" read to the user as "the event changed in the meantime" (ADR 0021); `errorText` (`src/i18n/index.ts`) now says "the event no longer exists" for `Meanwhile::Deleted` (test in `src/i18n/index.test.ts`).
- Fixed: the combined test (`core/tests/stale_edits.rs`) now checks that the combination is written as a Snapshot of the user's own.
- Fixed: `tauriCore.test.ts` mocked a bare Event Entry ID as the answer of `editEvent` and `rescheduleEvent`; it now answers a `SavedEdit`, and the test is renamed.
- Fixed, comments made untrue: `CoreError::ChangedSinceRead` (`error.rs`, now also "or was deleted", its message too), `Meanwhile::Deleted` (an Occurrence the rule no longer gives is `Changed` in the times, by the decision above), `OccurrenceReference` (`event/mod.rs`: a stale change is compared or refused), the comparison's module doc (`comparison/mod.rs`: the Stale Edit calls `compare_event`, and its sides), `windowDialogs.svelte.ts` `save` (a Stale Edit is combined; only a refusal is shown until 291; the dropped `combined_with`). `event_ids.rs`'s `the_id_of_a_deleted_event_is_not_found` renamed to `..._reads_as_not_found_and_changes_as_deleted`.
- Fixed: `edit_event` worked out the touched groups twice; `Stale::of` takes them. `Stale::now` renamed `current`, `alone`'s `was` renamed `applied_to`; `VersionsRead` imported.
- Declined: an Occurrence of the rule removed meanwhile is refused `Changed { [Times] }`, not `Deleted`, as the decision above on an Occurrence present on one side says; 306 compares it as a Clash. Strongest con: until then the window says "changed" for an Occurrence that is gone.
- Declined: the fake core gives the combined and the refused answers only by its samples, and no window test drives them; the window acts on none of them until 291 and 301. Strongest con: nothing in the window tests the new answers yet.
- Declined: with "save mine", `combined_with` names the later change's groups the user's change overrode too; "save mine" goes with 311. Strongest con: 291's toast must not be built on it before 311.
- Declined: the clash rule in two places (`combined` and `clashing_groups`, `comparison/mod.rs`) and the shown groups in three (`SHOWN`, `combined`'s literal, `ShownGroup`): 307 removes the rule from both. Strongest con: until 307 a change to the rule must be made twice.
- Declined: `alone` and `edit_opened` take seven arguments, `alone` building the Changing as read from the `Stale`; 311 replaces the Stale path. Strongest con: the long lists stay through 307 to 310.
- Declined: `Meanwhile::Changed { groups }` holds the clashing groups when compared and the touched ones when not; by 306 and 311 every Stale Edit is compared. Strongest con: the meaning stays split until 306.
- Declined: the `.expect`s in `uid_versions` (`event/mod.rs`) and `Stale::compared` are held by how callers build their input; 303 replaces that input. Strongest con: a wrong input panics until then.
- Declined: GLOSSARY's **Clash** counts "deleted against changed", where the code has a separate `Meanwhile::Deleted`; 311 answers both as Divergences.
- Decision, for review (still open from the build): **`FieldGroup` the public type.** The review adds a second con: An Event's History names the same groups by `ShownGroup`, so the window gets two enums for one concept. Follow-up 319.
- Decision, for review (still open from the build): **`Meanwhile` with its `Deleted` case** stays as built.
- Follow-up: 319, An Event's History names the comparison's Field Groups (needs triage, blocked by 307). Rewritten the same day with the user: 319, An Event's History shows the Field Group Comparison's rows, collapsible, the Unimplemented Fields shown as "Other details" shows them; `ready-for-agent`, blocked by 186 and 311, after 316.
- New terms (code only): **touched groups** (`comparison::touched_groups`, `Opened::touched_since`), the Field Groups a later change changed against the versions read; **clashing groups** (`comparison::clashing_groups`), those that make ours and theirs a Clash against the base; **shown groups** (`comparison::SHOWN`), Title, Location and Description; **changes alone** (`Opened::changes_alone`), a single Event or an Exception, whose change writes no other Event Entry; `Opened::versions_at`, `uid_versions`, `EntryVersionContent::of_row`, `keys_of`, `changed_at`, `ByGroup::groups`, `Stale::recurring_read`, `Stale::current`, `Stale::compared`, `applied_to`, and the test helpers `change_meanwhile` and `stale_edit`.

Conformance Breaches: none

Approved by the user (2026-12-25), the two decisions left for review: **`FieldGroup` the public type** (319 makes An Event's History use the comparison's rows, so `ShownGroup` goes), and **`Meanwhile` with its `Deleted` case**, until 311 replaces it (311's "Replaces" now says `Meanwhile::Deleted` goes).
