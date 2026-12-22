# 293: The details of an Occurrence are read by its identity

**What to build:** From the grilling of ticket 291 (with the user, 2026-12-21, Q9 a and Q10 b). The window reads an opened Occurrence's details by its Occurrence Identity in one read, which gives its times and Event Kind with the rest, so the kind and (from 294) the Occurrence Reference can't come from two reads. The selection is the identity, and the "whole" flag goes.

- **The read:** `Event` (`core/src/event/mod.rs`) becomes `OccurrenceDetails` (code only), read by `Core::occurrence_details(identity)` in place of `Core::event(id)` (`core/src/lib.rs`). For an identity with a recurrence ID it gives the Occurrence's own times and Event Kind; for one without, the Event Entry's. `Event.id` goes: the details carry their identity. `EventNotFound` where the identity names nothing current, as today. The write names (`edit_event`, `edit_occurrence` …) stay; renaming `edit_event` is a later follow-up.
- **The window:** `openedOccurrence` (`src/lib/windowDialogs.svelte.ts`, finding the Occurrence among the grid's by name) goes, as the details hold its times and kind. The Selection Key (`windowModel.svelte.ts`) becomes the identity; `name: null` for "opened whole" goes. The Asks First dialog (`src/App.svelte`) opens details by an identity without recurrence ID.
- **The Scope Prompt:** an Exception asks it wherever it was opened (from the grid or by its ID alone), as its kind says. A Recurring Event opened without a recurrence ID changes whole and asks none, as today.
- **Transient breakage:** allowed where it saves work.

Spec: "Creating and editing Events" (no change but the Exception's prompt). ADR 0022. Layout: "By phase", 293.

**Blocked by:** 292

**Status:** done

**Effort:** M

- [x] `Core::occurrence_details` replaces `Core::event`; an Occurrence of the rule, an Exception, a single Event and a Recurring Event opened whole each read their own times and kind (a core test each)
- [x] The window no longer looks an opened Occurrence up in the grid's Occurrences; the selection is the identity
- [x] An Exception opened by its ID alone asks the Scope Prompt on Save (a window test)
- [x] The details of an Occurrence whose Exception is created or removed meanwhile close or follow as today (the existing tests pass)

## Comments

- 2026-12-22: Started from commit 4e60ac0578d2061f96cabef33c81405f5643d166.
- 2026-12-22: With the user, the fifth decision for review changed: creating an Event answers the new Event Entry's ID (`Core::create_event`, the `create_event` command, `CoreApi.createEvent`), as `edit_event` and `reschedule_event` do, not its details read back after the write. One rule for the writes, and a failure always means nothing was created: a read back that failed after the write was saved reported a created Event as not created, which invited a duplicate. Strongest con: the core tests that check what was created read the details themselves, through the test helper `details` (`core/tests/support/mod.rs`, code only; the user approved the term).
  - Conformance Breaches: none.
- 2026-12-22: With the user, the fourth decision for review kept: Delete offers "This event" wherever Save asks the Scope Prompt (`asksScope`), an Exception opened from the Asks First dialog included; the spec's US-44 says so now.
  - Conformance Breaches: none.
- 2026-12-22: With the user, the second decision for review kept, its con ended: the details still follow an Exception made, or removed, at the Occurrence since, and the grid now marks the identity of the details read, or of those the editor started from, in place of the Selection Key, which stays what the details are read by (`WindowDialogs.selected`). The user's priority: the details and the grid agree; an Occurrence that stops being followed is the lesser harm. Strongest con: two identities are held, the Selection Key to read by and the details' to show, mark and act on. `load_details` finds the Exception with the lookup the writes use (`Loaded::exception_index_at`, code only, new term). Window tests: "what the grid marks".
  - Conformance Breaches: none.
- 2026-12-22: With the user, the first decision for review changed: the details read answers `eventNotFound` only where the Event is gone, and `occurrenceNotFound` where the Event is current but the identity names none of its Occurrences (a recurrence ID the rule no longer gives, an Exception's ID with a recurrence ID, a recurrence ID that doesn't fit its Event), as the writes do; the window closes the details on either. Strongest con: two codes mean "close the details", so a later reaction to one may miss the other. Window test: "details close once their Event or its Occurrence is gone" for both codes.
  - Conformance Breaches: none.
- 2026-12-22: Implemented.
  - Decision, for review: `Core::occurrence_details` answers `eventNotFound` for every identity that names no current Occurrence, misshaped ones too (an Exception's ID with a recurrence ID, a recurrence ID whose form doesn't fit its Event, a Recurring Event that no longer repeats), since the window can't tell stale from misshaped. Strongest con: a window bug building a wrong identity closes the details rather than showing an error.
  - Decision, for review: the details of `{Recurring Event, recurrence ID}` follow an Exception made since at that recurrence ID: they read the Exception, with its own identity (`core/tests/recurrence_scopes.rs`, `the_details_of_an_occurrence_follow_the_exception_made_since`). Strongest con: the Selection Key stays the old identity, so the grid no longer marks the Exception the details show.
  - Decision, for review: Save and Delete act on the identity and Event Kind of the details read (the editor keeps both from that one read), not on the Selection Key. Strongest con: two identities are in play, the key for reading and marking, the details' for writing.
  - Decision, for review: one rule (`asksScope`, `src/lib/windowDialogs.svelte.ts`) for Save and for Delete: an Exception, wherever it was opened, and an Occurrence of the rule ask; a single Event and a Recurring Event opened whole ask none. So an Exception opened from the Asks First dialog now offers "This event" on Delete too. Strongest con: a change to Delete the ticket names only for Save.
  - Decision, for review: `Core::create_event` answers the details of the new Event opened whole. Strongest con: nothing in the window reads them.
  - Built: `Event` is `OccurrenceDetails` and carries its `identity` in place of `id`; `Core::occurrence_details(identity)` (`core/src/lib.rs`, through `Opened::load_details` in `core/src/event/mod.rs`) replaces `Core::event`, an Occurrence of the rule reading its own times and the Recurring Event's kind; the Tauri command is `occurrence_details`. The Selection Key is the Occurrence Identity (`SelectionKey` and `name` go), `openedOccurrence` goes, the details show their own Shown Times, and the Asks First dialog opens `{ event }`.
  - Tests: core tests `the_details_of_each_occurrence_are_its_own`, `a_recurring_event_opened_whole_has_its_own_times`, `the_details_of_an_occurrence_follow_the_exception_made_since`, and refusals added to `an_identity_whose_recurrence_id_does_not_fit_its_event_is_refused` and `an_identity_whose_occurrence_the_rule_no_longer_gives_is_gone`; window test "an edit of an Exception opened by its ID alone asks the Scope Prompt" (`src/lib/windowDialogs.test.ts`), which fails without the Exception rule. Window tests now script the details of a rule Occurrence with its own identity and times (`seriesDetails`, `src/test/answers.ts`).
  - Switched-off tests: none turned off or on.
  - Departures: the layout plan's Selection Key line carries `(changed in ticket 293: …)`. The core tests' helpers read an Occurrence's Event whole (`OccurrenceIdentity::of_event(occurrence.identity.event)`), as `Core::event` did.
  - New terms (code only): **`OccurrenceDetails`** (the ticket's), **`Opened::load_details`**, **`asksScope`**, **`seriesDetails`**, **`#readOpenedDetails`**, **`#detailsRead`**.
  - Conformance Breaches: none.
