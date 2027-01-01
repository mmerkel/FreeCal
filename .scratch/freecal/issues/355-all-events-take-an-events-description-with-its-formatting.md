# 355: All events take an event's description with its formatting

**What to build:** Where a change for "all events" or "this and following events" is made on an Exception with a description of its own, the series takes that description (ticket 262), but as the plain text the editor shows, also where the user left it as it was and it is stored as HTML. The series' description then has no formatting any more, and the Exception, which keeps its own as stored since 218's review, counts as having a description of its own beside it. An unchanged description should reach the series as stored: its text with whether it is HTML (`Changes::of` and `Changes::follow`, `core/src/event/scope.rs`).

- **Not here:** the HTML beside a plain description (`X-ALT-DESC`) of the Exception. The series loses its own, as its description changes, and doesn't take the Exception's.

Spec: US-42, US-43; "Recurrence". ADRs 0017.

**Blocked by:** none

**Status:** needs-triage

**Effort:** S

**Version:** unassigned

- [ ] An Exception whose description is stored as HTML, its title changed for all events: the Recurring Event's description has the same formatting as the Exception's, and the Exception has no description of its own any more (test through the core interface)
- [ ] The same for "this and following events"
- [ ] A description the user changed in the edit is stored as today

## Comments

- 2027-01-01: From the review of 218. Strongest con: it is rare, as it needs an Exception with a formatted description of its own and a change for all events made on it, and no text is lost, only the formatting.
- 2027-01-01, the user: the HTML description is to become a Managed Field of its own in the not too distant future; this ticket then goes into that work. It stays unassigned until then.
