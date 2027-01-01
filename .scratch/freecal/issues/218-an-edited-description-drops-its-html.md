# 218: An edited description drops its HTML

**What to build:** Ticket 122's rule that an edited description drops `X-ALT-DESC`, so Outlook and Thunderbird don't keep showing the old HTML in its place, lived only in the patching writer (`Group::write` and `Group::of`, `git show 2c5258a:core/src/sync/caldav/resource/write.rs`), which 187 deleted. From 186 on, the Unimplemented Fields keep an Unimplemented Field `ical:X-ALT-DESC`, like any property FreeCal doesn't otherwise handle, and the new writer (176) writes it back whole, so after 187 a description edited in FreeCal goes to the server beside the stale HTML. Found in the review of 177, which groups `ical:X-ALT-DESC` with the description in the Event Comparison (`unimplemented_field_group`, `core/src/comparison/mod.rs`).

- **Where:** wherever the user's edit of an Event's description makes its new Entry Version (186's path through the `SnapshotWriter`): when the description changes, the new version loses every Unimplemented Field `ical:X-ALT-DESC`. One function, used by every edit that can change the description (a single Event, each scope of a Recurring Event); an Undo restores a whole version and needs nothing.
- **Not here:** a description that came in as HTML (`description_html`) keeps its own rule; an Incoming Sync never drops anything.

Spec: "Untrusted content"; "Sync engine". ADRs 0017 ("Part of the version"). Layout: "By ticket", 218.

**Blocked by:** 186, 187

**Status:** done

**Effort:** S

**Version:** 0.1

- [x] Editing the description of an Event with an `X-ALT-DESC` sends a resource without it; editing its title keeps it (tests through the core interface)
- [x] Each scope of a Recurring Event's edit follows the same rule, with a test
- [x] 177's Event Comparison combines one side's edited description (without its HTML) with an alarm the other side added, already tested in `the_html_description_goes_with_the_description`; a test through the edit shows the edit gives that shape

## Comments

- 2026-11-28: From the review of 177. Strongest con: an `X-ALT-DESC` a client keeps in sync with the description on purpose is lost on FreeCal's edit, where a smarter rule would rewrite it from the plain text; ticket 122 chose dropping for the same reason.
- 2027-01-01: Started from commit c718c3a.
- 2027-01-01: Built, in the run of part B, 192 to 18.
  - **Built:** an edit that changes an Event's description drops the HTML of it that Outlook and Thunderbird show (`X-ALT-DESC`) from the new Entry Version, so the next send leaves it out. Every edit, in any scope, already goes through one function (`EntryVersionContent::edited`, `core/src/event/carry/mod.rs`), which drops the Unimplemented Fields describing a changed Managed Field. It now also counts a property the Property Rules keep with a Managed Field (`Field::KeptWith`, `core/src/ical/mod.rs`), by the same rule the Event Comparison groups them by, so neither names `X-ALT-DESC` itself. An Undo brings the HTML back; an Incoming Sync and an import don't go through it.
  - **Scopes:** "this event" drops it on the Exception alone; "this and following events" on the new Recurring Event, not on the ended one; "all events" on the Recurring Event and on each Exception that takes the new description, while one with a description of its own keeps its HTML.
  - **Tests:** box 1 against Radicale (`the_html_description_goes_with_an_edit_of_the_description_alone`, `core/tests/caldav_send.rs`); box 2 through the core interface (`a_description_edited_in_any_scope_drops_its_html`, `another_title_in_any_scope_keeps_the_descriptions_html`, `core/tests/unimplemented_fields.rs`), with the Undo; box 3 in `the_html_description_goes_with_the_description` (`core/src/comparison/tests.rs`), whose edited side now comes from the edit itself. Those of the drop failed before the change. Switched-off tests: none.
  - **Decisions, for review** (the user was away):
    1. The rule is general: an edit drops whatever property the Property Rules keep with the Managed Field it changes, not `X-ALT-DESC` by name. Today that is the only one, as the other `KeptWith`, `VTIMEZONE`, is a component, which goes only when nothing uses it. Alternative: a check for `X-ALT-DESC` in the edit. Strongest con: a later property marked `KeptWith` only to be compared with a Managed Field would also be dropped by an edit, without anyone deciding that.
    2. ADR 0017 is not amended, though it names only unknown parameters and value forms as what an edit of a Managed Field drops. Alternative: add there "and a description's `X-ALT-DESC`, as it described the old value (ticket 218)". Strongest con of leaving it: the ADR's list of what an edit drops is incomplete.
  - **Builds on:** none.
  - **Near misses:** none.
  - **New terms.** Code only: `belongs_to` (was `read_into`), the Managed Field whose value an Unimplemented Field describes.
  - **Layout plan:** "By ticket", 218, amended: no function of its own.
  - **Follow-up tickets:** none.
  - Conformance Breaches: none
- 2027-01-01: Review of c718c3a..7a5caf9. Both axes were reviewed in one session, without sub-agents, as the ticket is small.
  - **Fixed: a description left as it was could lose its HTML.** In a change for "all events" or "this and following events" made on an Exception whose own description is stored as HTML, the series takes that description (262), and the Exception was given it too, as plain text. So the Exception lost its formatting, and since this ticket its `X-ALT-DESC`, though the user changed only the title. A description that reads as the new one does already now stays as stored (`Changes::follow`, `core/src/event/scope.rs`), which also holds for the other Exceptions with "Also change the description" ticked. Test, failing before: `a_description_saved_as_it_was_keeps_its_html` (`core/tests/unimplemented_fields.rs`).
  - **Checked, no finding:** every other edit compares the description with the text the editor showed, so one saved unchanged, or changed and changed back before saving, keeps its HTML, with line breaks or stored as HTML too. Changed back in a second save, the HTML is gone, as the first save dropped it; an Undo brings it back.
  - **Decision 2, settled: fixed.** ADR 0017 now names the description's `X-ALT-DESC` among what an edit drops, where it speaks of the unknown parameters and in its consequences. It only records what this ticket decided. Decision 1's general rule is not in the ADR, as it is still for review.
  - **Declined:** the edit (`belongs_to`) and the Event Comparison (`unimplemented_field_group`) each match `Read` and `KeptWith` of a Property Rule. Strongest con: a third kind must be added in both; the compiler names both places.
  - **Declined:** a property, not a component, that another client names `VTIMEZONE` inside an Event now goes with a change of the times. Strongest con: content of another client is dropped; no client is known to write one.
  - **Decision still for review:** 1, as built.
  - Near miss: none; no later ticket of the part builds on decision 1. Stop: none.
  - **New terms,** still for approval: code only, `belongs_to`. The review adds none.
  - **Follow-up tickets:** 355 (unassigned), the series takes an Exception's unchanged description with its formatting.
  - Conformance Breaches: none
- 2027-01-01, the user, on the decisions the part's report listed to keep as built: ok, they stay, the internal ones and the code names of the comments above included.
