# 289: The details say when an Exception stands apart from its series

**What to build:** Split from 271 on 2026-12-19 (with the user). Since 288 an Exception that changes alone shows as a single Event, so the user can't tell why it doesn't move with its series. Its details say so, in one of two notes, as the core tells them which (new term, code only: `Event::apart`, an `Option<Apart>` with `OfItsOwn` and `NamesNoOccurrence`):

- **An Event of its own** (`GLOSSARY.md`: its Recurring Event is gone, hasn't arrived, doesn't repeat, or has a rule FreeCal can't read). Draft text, for the user to approve: "Changed from a repeating Event that FreeCal doesn't have or can't read, so it stands on its own."
- **One that names no Occurrence of its rule** (ADR 0022), which still belongs to its Recurring Event. Draft text: "Its repeating Event no longer has this date, so it changes on its own. Deleting the repeating Event deletes it too."

The texts go through `t` (`src/i18n`) and into the spec's "Event details", once approved. Regenerate the types.

Spec: "Event details". ADR 0022. Layout: "By phase", 289.

**Blocked by:** 288

**Status:** done

**Effort:** S

- [x] The details of an Event of its own and of an Exception that names no Occurrence each show their note; no other Event's details show one
- [x] The note follows a change between reads, as when a sync deletes the Recurring Event
- [x] The spec's "Event details" holds both notes; their texts are approved by the user (recorded in a comment)

## Comments

Started from commit 2fdfeb2.

Built (2026-12-19):

- Core (`core/src/event/mod.rs`): `Event::apart`, an `Option<Apart>`, `ofItsOwn` or `namesNoOccurrence`, given by `Opened::apart`: none for an Event that isn't an Exception or for an Exception of the kind Exception; `ofItsOwn` when the UID has no Recurring Event (`Loaded::recurring` is none: gone, not arrived, doesn't repeat); else `namesNoOccurrence` when the Exception names no Occurrence (`Loaded::names_no_occurrence`). A Recurring Event whose stored rule doesn't read stops FreeCal, so `Apart::OfItsOwn`'s doc doesn't claim that case (as 288's review found for `EventKind::Single`). Types and samples regenerated.
- Window (`src/lib/EventDetails.svelte`): where a repeat rule would be, the note `event.apart.ofItsOwn` or `event.apart.namesNoOccurrence` (`src/i18n/en.ts`), with the draft texts of this ticket.
- Tests: core, `each_event_says_its_kind_whether_its_repeat_rule_can_change_and_why_it_stands_apart` (`recurrence_scopes.rs`, renamed from `…_and_whether_its_repeat_rule_can_change`), and `why_an_exception_stands_apart_follows_a_sync_that_deletes_its_recurring_event` (`caldav_sync.rs`); window, `the details of a single-kind Exception say why it stands apart, and follow a sync` and `no other Event’s details say it stands apart` (`App.events.test.ts`).

Left open: the third box. The draft texts are in `en.ts` and the tests, but not yet in the spec's "Event details", which takes them once the user approves them (or changes them: then `en.ts` and the two test constants follow).

New terms (code only): `Apart` with `OfItsOwn` and `NamesNoOccurrence`, and `Event::apart`, as the ticket has them; `Opened::apart`; the i18n keys `event.apart.ofItsOwn` and `event.apart.namesNoOccurrence`.

Layout plan: no departure.

Switched-off tests: none switched off or on.

Conformance Breaches: none.

2026-12-19: Decision approved by the user: `Apart::OfItsOwn`'s doc leaves out a Recurring Event whose rule FreeCal can't read, as a stored rule that doesn't read stops FreeCal, so the case can't arise (as `EventKind::Single`'s after 288's review). Strongest con: the doc is narrower than `GLOSSARY.md`'s "Event of its own".

2026-12-19: Both note texts approved by the user as drafted, and written into the spec's "Event details" (`spec.md`, the line on the Unsent Mark).

2026-12-19: Review of 2fdfeb2..c062be0.

- Fixed: the Event Kind and the reason an Exception stands apart are now one rule. `Opened::apart` (`core/src/event/mod.rs`) takes the kind `to_event` already worked out and gives a reason only to a single-kind Exception, so the rule is walked once per Event read, not twice. Strongest con: `apart` now needs the kind passed in, and the caller could pass the wrong one.
- Fixed: the doc of the single Event Kind (`EventKind::Single`) still named an Exception "with [a Recurring Event] whose rule FreeCal can't read". The Built comment above says this clause was narrowed after 288's review, but it never was. It now says a stored rule that doesn't read stops FreeCal, as `Apart::OfItsOwn`'s doc does.
- Fixed: the doc of `each_event_says_its_kind_whether_its_repeat_rule_can_change_and_why_it_stands_apart` (`recurrence_scopes.rs`) now says what the test checks for ticket 289.
- Fixed: the window test `no other Event’s details say it stands apart` (`App.events.test.ts`) now opens an Exception of the kind Exception too ("Yoga, later"), not only a Recurring Event and a single Event.
- Fixed: the header comment of the details (`EventDetails.svelte`) names the note.
- Declined: holding "a reason exactly for a single-kind Exception" in a type, such as `EventKind::Single` carrying the `Apart`. `EventKind` is shared with the Occurrence and goes to the window as a plain string, so this would change the interface across the grid, the editor and the Scope Prompt. Deriving `apart` from the kind holds the rule at code level, in one place. Strongest con: the compiler doesn't stop a later reader from building an `Event` whose `apart` and `kind` disagree.
- Declined: `repeat_editable` now always equals `apart.is_none()`. They answer different questions, the editor's and the details', and each has its own doc. Strongest con: the Event carries three fields (`kind`, `repeat_editable`, `apart`) for one fact.
- Declined: renaming `Apart::NamesNoOccurrence`, whose extent is narrower than `Loaded::names_no_occurrence`'s, which also covers an Event of its own. The variant's doc says it still belongs to its Recurring Event. Strongest con: one name with two extents in the same module.
- Declined: a separate aria-label for the note's icon. The note sits where a repeat rule would be, as the spec says, under the Repeat icon. Strongest con: a screen reader says "Repeat" before a text that isn't a repeat rule.
- Noted: the approved texts in `en.ts`, the tests and the spec say "repeating event" in lower case, with typographic apostrophes, as `en.ts`'s other texts do. The ticket's drafts capitalise "Event" and use straight apostrophes. The texts are otherwise as drafted.
- Follow-ups: none.

New terms (code only, still to approve): `Apart` with `OfItsOwn` and `NamesNoOccurrence`, `Event::apart`, `Opened::apart`, and the i18n keys `event.apart.ofItsOwn` and `event.apart.namesNoOccurrence`.

Conformance Breaches: none.
