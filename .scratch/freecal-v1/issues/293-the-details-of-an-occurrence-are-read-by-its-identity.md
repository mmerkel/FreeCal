# 293: The details of an Occurrence are read by its identity

**What to build:** From the grilling of ticket 291 (with the user, 2026-12-21, Q9 a and Q10 b). The window reads an opened Occurrence's details by its Occurrence Identity in one read, which gives its times and Event Kind with the rest, so the kind and (from 294) the Occurrence Reference can't come from two reads. The selection is the identity, and the "whole" flag goes.

- **The read:** `Event` (`core/src/event/mod.rs`) becomes `OccurrenceDetails` (code only), read by `Core::occurrence_details(identity)` in place of `Core::event(id)` (`core/src/lib.rs`). For an identity with a recurrence ID it gives the Occurrence's own times and Event Kind; for one without, the Event Entry's. `Event.id` goes: the details carry their identity. `EventNotFound` where the identity names nothing current, as today. The write names (`edit_event`, `edit_occurrence` …) stay; renaming `edit_event` is a later follow-up.
- **The window:** `openedOccurrence` (`src/lib/windowDialogs.svelte.ts`, finding the Occurrence among the grid's by name) goes, as the details hold its times and kind. The Selection Key (`windowModel.svelte.ts`) becomes the identity; `name: null` for "opened whole" goes. The Asks First dialog (`src/App.svelte`) opens details by an identity without recurrence ID.
- **The Scope Prompt:** an Exception asks it wherever it was opened (from the grid or by its ID alone), as its kind says. A Recurring Event opened without a recurrence ID changes whole and asks none, as today.
- **Transient breakage:** allowed where it saves work.

Spec: "Creating and editing Events" (no change but the Exception's prompt). ADR 0022. Layout: "By phase", 293.

**Blocked by:** 292

**Status:** ready-for-agent

**Effort:** M

- [ ] `Core::occurrence_details` replaces `Core::event`; an Occurrence of the rule, an Exception, a single Event and a Recurring Event opened whole each read their own times and kind (a core test each)
- [ ] The window no longer looks an opened Occurrence up in the grid's Occurrences; the selection is the identity
- [ ] An Exception opened by its ID alone asks the Scope Prompt on Save (a window test)
- [ ] The details of an Occurrence whose Exception is created or removed meanwhile close or follow as today (the existing tests pass)
