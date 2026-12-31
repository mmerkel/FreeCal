# 292: An Occurrence is named by its Occurrence Identity

**What to build:** From the grilling of ticket 291 (with the user, 2026-12-21). The flat Occurrence Identity replaces the Occurrence Name, so the window and the core name an Occurrence with one value, which also says which Event its details open. A rename with no change for the user; it is the base the Occurrence Reference (294) is built on.

- **The type:** `OccurrenceName` (`core/src/event/mod.rs`, untagged, `{ event }` or `{ recurringEvent, recurrenceId }`) becomes `OccurrenceIdentity`, `{ event: EventEntryId, recurrenceId?: RecurrenceId }`, `deny_unknown_fields`. `event` is the Exception's ID for an Occurrence an Exception changed, the Recurring Event's for any other Occurrence of its rule, and the Event's own for a single Event or a Recurring Event opened whole. A recurrence ID only for an Occurrence no Exception changed: an Exception's can change its form and its ID already identifies it.
- **What goes:** `Occurrence.event` (the identity's `event` is the Event its details open) and the `OccurrenceName::event()` helper; `Core::delete_occurrence`, `edit_occurrence`, `reschedule_occurrence` and the counts (`core/src/lib.rs`) take the identity. `Event.id` stays until 293, which replaces `Event`.
- **The window:** `src/lib/occurrenceName.ts` becomes `occurrenceIdentity.ts` (`identityText`, `sameIdentity`), still the only place turning an identity into text; the grid's ID (`src/lib/gridDrag.ts`) is its text; the window reads `identity.event` where it read `occurrence.event`. The Selection Key (`windowModel.svelte.ts`) keeps its shape until 293, with `name` an identity.
- **Transient breakage:** allowed where it saves work (redesign plan); a test switched off names this ticket's successor that switches it on.

Spec: none (no change for the user). ADR 0022, ADR 0023. Layout: "By phase", 292.

**Blocked by:** 290

**Status:** done

**Effort:** M

- [x] `OccurrenceIdentity` replaces `OccurrenceName` in the core and the generated types; an Exception's identity has no recurrence ID, an Occurrence of the rule's has one (a core test of each case, a single-kind Exception included)
- [x] `Occurrence.event` is gone; the window opens details and finds an Occurrence by its identity
- [x] A recurrence ID that names no Occurrence any more is refused as before (the existing tests pass with the new type)
- [x] Nothing changes for the user
- [x] `GLOSSARY.md` follows: no "Occurrence Name" left outside closed tickets (the glossary entry is replaced already)

## Comments

- 2026-12-21: Started from commit 0cb9ea1b923d64fedc395f3dbf06de9b7619a491.
- 2026-12-21, implementation:
  - **Decision, for review:** the grid's callbacks hand the Occurrence Identity alone: `onopenevent(identity)`, `onreschedule(identity, kind, shownTimes)` (`src/lib/CalendarGrid.svelte`), and `Reschedule` (`src/lib/gridDrag.ts`) drops its `event`; `WindowDialogs.reschedule` moves a single Event by `identity.event`. Strongest con: `openDetails(event, name)` still takes both until 293, so App passes `identity.event` beside the identity, one value twice.
  - **Decision, for review:** `identityText` (`src/lib/occurrenceIdentity.ts`) leaves out a field that is `undefined`, so `{ event, recurrenceId: undefined }` and `{ event }` are one identity, as TypeScript lets the window write either. Strongest con: a rule of the window's own; the core never sends `undefined`, so it guards only test-made or window-made identities.
  - **Decision, for review:** the core reads `"recurrenceId": null` as no recurrence ID (`#[serde(default)]` on the `Option`), and leaves the field out when it writes one without. Strongest con: two spellings of one identity are accepted at the interface; refusing `null` would need a custom deserializer for no reader that sends it.
  - Built: `OccurrenceIdentity` (`core/src/event/mod.rs`), `{ event, recurrenceId? }`, `deny_unknown_fields`, with `OccurrenceIdentity::of_event`; `Occurrence.identity` in place of `event` and `name`; `Opened::load_occurrence`, `cancel_occurrence`, `exception_counts`, `edit_occurrence` and the `Core` operations take it; the Tauri commands take `identity` (`src-tauri/src/main.rs`, `src/core/tauriCore.ts`). The window: `src/lib/occurrenceIdentity.ts` (`identityText`, `sameIdentity`); the grid's `extendedProps` hold `identity`, read by `identityOf` (`gridDrag.ts`), in place of `eventOf` and `nameOf`; the Selection Key's `name` is an identity.
  - Tests: `an_identity_has_a_recurrence_id_only_where_no_exception_changed_it` (`core/tests/recurrence_scopes.rs`) replaces `the_event_an_occurrence_opens_is_the_one_its_name_names`, over every Event Kind with both single-kind Exceptions; `an_identity_of_another_shape_is_refused` (`core/src/store/mod.rs`) now accepts `{ event, recurrenceId }`; `gridDrag.test.ts` checks an `undefined` recurrence ID. The refusal of a recurrence ID that names no Occurrence passes unchanged (`an_exceptions_id_with_a_recurrence_id_is_refused`, `an_identity_whose_occurrence_the_rule_no_longer_gives_is_gone`).
  - Switched-off tests: none turned off, none named this ticket.
  - New terms (code only): **`OccurrenceIdentity::of_event`**, the identity of an Event by its ID alone; **`identityOf`** (`gridDrag.ts`), the identity the grid keeps for an Occurrence; test helpers **`identity_at`** (`core/tests/support/mod.rs`, was `named`) and **`seriesIdentity`** (`src/test/answers.ts`, was `seriesName`).
  - Left: ticket 291's grilling record still says "Occurrence Name" where it records what was replaced; left as written.
  - Conformance Breaches: none.
- 2026-12-21: The user approved the three decisions for review.
- 2026-12-21: Review of 0cb9ea1..93bdd53.
  - Fixed, comments the new code made untrue: the doc of `OccurrenceIdentity` (`core/src/event/mod.rs`, copied into `types.generated.ts`) said the window only compares an identity whole; it compares it whole and reads its `event`. The header of `src/lib/occurrenceIdentity.ts` said the window reads `event` only to open the details; it now says `event` is the Event the details open, which the mark of the Selection Key and the move of a single Event read too. The doc of `an_identity_of_another_shape_is_refused` (`core/src/store/mod.rs`) spoke of "the shape it partly matches", which went with the untagged enum.
  - Fixed: `WindowDialogs.openDetails` takes `identity`, not `name` (the Selection Key's field alone keeps `name` until 293).
  - Fixed: `identityText` builds its text from `event` and `recurrenceId` in place of sorting any set of fields; the approved rule (an undefined recurrence ID is none) holds.
  - Fixed: the test helper `rid_of` (`core/tests/support/mod.rs`), left a one-field read, is gone.
  - Fixed: `an_identity_has_a_recurrence_id_only_where_no_exception_changed_it` now checks the identity's ID is the Exception's own (its entry stores a recurrence ID) and never its Recurring Event's, where it only compared kind and title.
  - Fixed: no test checked that a Recurring Event's ID alone names none of its Occurrences; `an_exceptions_id_with_a_recurrence_id_is_refused` checks it for every Occurrence function and is now `an_identity_whose_recurrence_id_does_not_fit_its_event_is_refused` (`core/tests/recurrence_scopes.rs`).
  - Declined: a maker for a rule Occurrence's identity beside `OccurrenceIdentity::of_event` (built by hand in four places). Strongest con: four struct literals stay, but each says plainly what it holds and a maker would be one more name.
  - Declined: "Occurrence Name" in ticket 291's comment of 2026-12-19 and in the layout plan's "changed in ticket NN" notes: dated records of what was. Strongest con: the box's wording doesn't exempt them; a reader of 291 meets the old term.
  - Noted, approved already: `openDetails(identity.event, identity)` passes one value twice until 293.
  - New terms (code only), still to approve: **`OccurrenceIdentity::of_event`**, **`identityOf`**, **`identity_at`**, **`seriesIdentity`** (as in the implementation comment).
  - Conformance Breaches: none.
