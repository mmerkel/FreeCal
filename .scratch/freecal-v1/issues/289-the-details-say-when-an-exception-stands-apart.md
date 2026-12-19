# 289: The details say when an Exception stands apart from its series

**What to build:** Split from 271 on 2026-12-19 (with the user). Since 288 an Exception that changes alone shows as a single Event, so the user can't tell why it doesn't move with its series. Its details say so, in one of two notes, as the core tells them which (new term, code only: `Event::apart`, an `Option<Apart>` with `OfItsOwn` and `NamesNoOccurrence`):

- **An Event of its own** (`GLOSSARY.md`: its Recurring Event is gone, hasn't arrived, doesn't repeat, or has a rule FreeCal can't read). Draft text, for the user to approve: "Changed from a repeating Event that FreeCal doesn't have or can't read, so it stands on its own."
- **One that names no Occurrence of its rule** (ADR 0022), which still belongs to its Recurring Event. Draft text: "Its repeating Event no longer has this date, so it changes on its own. Deleting the repeating Event deletes it too."

The texts go through `t` (`src/i18n`) and into the spec's "Event details", once approved. Regenerate the types.

Spec: "Event details". ADR 0022. Layout: "By phase", 289.

**Blocked by:** 288

**Status:** ready-for-agent

**Effort:** S

- [ ] The details of an Event of its own and of an Exception that names no Occurrence each show their note; no other Event's details show one
- [ ] The note follows a change between reads, as when a sync deletes the Recurring Event
- [ ] The spec's "Event details" holds both notes; their texts are approved by the user (recorded in a comment)
