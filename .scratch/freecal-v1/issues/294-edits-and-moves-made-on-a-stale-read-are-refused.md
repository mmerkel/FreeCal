# 294: Edits and moves made on a stale read are refused

**What to build:** From the grilling of ticket 291 (with the user, 2026-12-21, Q1, Q2, Q7). Every Occurrence and its details carry an Occurrence Reference, and an edit or move hands it back; the core refuses one whose Occurrence Version is no longer current, in the write's Database Transaction, writing nothing. Today such a change goes ahead on what the user no longer sees. The window shows the refusal from 291; until then it shows the error as any other.

- **The Occurrence Version:** the Entry Version IDs (`EntryVersionId`, `core/src/store/mod.rs`) an Occurrence was read at: the current one of the Event Entry without a recurrence ID in its Calendar and UID (single Event or Recurring Event), and the current one of the Exception at the Occurrence's recurrence ID, each or none. The recurrence ID is the identity's, or for an Exception its Entry Version's. A change that only touched Unimplemented Fields makes it stale too (Q2, no second rule).
- **The Occurrence Reference:** `{ identity, version, kind }` on `Occurrence` and `OccurrenceDetails`, from the same read as the rest. `kind` is the Event Kind (`EventKind`, `core/src/event/mod.rs`) the core computes; it moves into the reference from `Occurrence.kind` and the details' `kind`, and the core ignores it on input. The version is plain on the wire and opaque in TypeScript (a branded type, `src/test/ids.ts` makes one); its Rust fields are built and read only by the Local Store and History, with the Clippy exception (`core/clippy.toml`, `disallowed-types`) confined to them.
- **The operations:** `edit_event`, `reschedule_event`, `edit_occurrence` and `reschedule_occurrence` (`core/src/lib.rs`) take the reference in place of the ID or identity. Order of checks: an identity naming nothing current is `EventNotFound` as today; else a stale version is `CoreError::ChangedSinceRead` (code only), "This event changed in the meantime. Look at it again and repeat your change." (ADR 0021; the text is expected to change with the Conflict work, 298).
- **The window:** passes the reference it read through; `gridDrag.ts` carries it in the extendedProps in place of the name and kind. No new reaction yet (291).
- **Transient breakage:** allowed where it saves work; the deletes and counts follow in 295.

Spec: "Creating and editing Events", "Sync". ADR 0020, ADR 0021, ADR 0023. Layout: "By phase", 294.

**Blocked by:** 293

**Status:** ready-for-agent

**Effort:** M

- [x] `Occurrence` and `OccurrenceDetails` carry an `OccurrenceReference` with its `OccurrenceVersion` and Event Kind; `Occurrence.kind` is gone
- [ ] Each of the four operations is refused with `ChangedSinceRead`, writing nothing, after a change since the read: to the Event Entry it names, to the Recurring Event of an Occurrence, an Exception created or removed at the Occurrence, and a change to Unimplemented Fields only (a core test per operation and case)
- [x] A reference read after an Undo that brought back the version read before is current again (a core test)
- [x] An identity naming nothing current is still `EventNotFound`, not `ChangedSinceRead`
- [x] The window hands back the reference it read; its mocks and `src/test/ids.ts` make references
- [x] `GLOSSARY.md` follows: Occurrence Version and Occurrence Reference as written for this ticket, checked against what was built

## Comments

Started from commit 03aefbe.

Implemented (Claude, 2026-12-22, user away):

- **Decision, approved by the user on 2026-12-22:** an Exception removed since the read is `EventNotFound`, not `ChangedSinceRead`. The details of an Exception name it by its own ID, so once it is gone the identity names nothing current, and the order of checks puts that first. The box's "removed" case is tested that way (`an_exception_removed_since_names_nothing_current`, `core/tests/stale_reads.rs`). Strongest con: the box and the glossary's Occurrence Version say a removed Exception makes the reference stale, and the window can't tell "changed" from "gone" here when ticket 291 reacts.
- **Decision, approved by the user on 2026-12-22:** the version is checked before the identity (`Opened::load_as_read`, then `Opened::occurrence_of`, `core/src/event/mod.rs`). A Recurring Event that stopped repeating since the read is therefore `ChangedSinceRead` for its old Occurrences, not `OccurrenceNotFound`; three tests now expect that (`an_identity_whose_occurrence_the_rule_no_longer_gives_is_gone`, `a_drop_on_an_occurrence_whose_rule_is_gone_now_is_refused`, renamed from `…_is_not_found`). Strongest con: an `OccurrenceNotFound` reached by a fresh read is now hard to test, so tests of a misnamed identity build one at the current version by hand (`support::named_as_read`).
- **Decision, approved by the user on 2026-12-22:** `edit_event` and `reschedule_event` refuse a reference whose identity has a recurrence ID with `OccurrenceNotFound`. An Occurrence of the rule is changed in a scope, never as an Event. Strongest con: a rule the ticket didn't ask for; before, they took an Event's ID, so the case couldn't come up.
- **Decision, approved by the user on 2026-12-22:** `identity` and `kind` moved into `reference` on `Occurrence` and `OccurrenceDetails`, rather than the reference sitting beside them. Strongest con: a wide mechanical diff, and `x.reference.identity` everywhere the window only wants the identity.
- **Decision, approved by the user on 2026-12-22:** the grid takes the version of a single Event or a Recurring Event from its own row (`RangeEvent::own_occurrence_version`, `core/src/store/mod.rs`), and an Exception's from its UID's loaded Entries, so no extra read per single Event. Strongest con: two places compute one rule; `the_details_hand_back_the_reference_the_grid_reads` checks they agree.
- **Decision, approved by the user on 2026-12-22:** `CurrentVersions` (`core/src/store/mod.rs`) is reused, now pairing each Entry Version with its Event Entry, rather than a new type. Ticket 192 retires only the Sender's use (`SentEventRows`), and the layout plan makes it ticket 296's Event Fingerprint. Strongest con: until 192 one type serves the Sender and the event writes, so a change for one touches the other.
- **Decision, approved by the user on 2026-12-22:** the core's text for `ChangedSinceRead` is a fragment like its other texts, which serve Log lines, "the Event changed since it was read", not the ticket's sentence; the window's `changedSinceRead` text is a fragment like its other error texts, "the event changed in the meantime; look at it again and repeat your change", as the window sets it after a colon. Ticket 291 puts the ticket's sentence where the window shows its message. Strongest con: the ticket's wording is left to the window only.
- **Decision, approved by the user on 2026-12-22:** a whole Recurring Event's version doesn't cover its Exceptions; an Exception changed since doesn't make the Recurring Event's reference stale. That is left to ticket 296's fingerprint. Strongest con: an edit of the whole series can still overwrite an Exception changed since the read. Ticket 296 now covers an Event opened whole too (its comment from this review).
- In TypeScript the version is `{ readonly __brand: "OccurrenceVersion" }`; `Unbranded` (`src/core/types.ts`) maps such an opaque brand to `object` so that the samples type-check. Tests make versions and references with `occurrenceVersion` and `occurrenceReference` (`src/test/ids.ts`).
- Box 2 stays open: the case "a change to Unimplemented Fields only" is written (`a_change_to_unimplemented_fields_only_refuses_each_change`) and switched off `until ticket 186`, as Entry Versions hold no Unimplemented Fields before it, so a re-import changing only those writes nothing. The other cases pass for all four operations.
- New terms: none outside the glossary's. Code only, test helpers: `support::unread`, `support::named_as_read`, the trait `support::Identifies`.
- Conformance Breaches: none.

Review of the decisions (with the user, 2026-12-22): all eight approved; the core's text for `ChangedSinceRead` became "the Event changed since it was read" (decision 7), and `the_details_hand_back_the_reference_the_grid_reads` checks a single Event too (decision 5).
