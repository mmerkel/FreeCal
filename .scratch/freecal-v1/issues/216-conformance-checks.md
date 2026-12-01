# 216: The Store Check reads every Event Version; the writer reads its own text back

**What to build:** Checks of `CODING_STANDARDS.md`'s "Conformance": the Local Store holds only values its readers read, and what the CalDAV writer writes conforms to RFC 5545 and RFC 4791, except for the content of properties and components FreeCal doesn't manage. Today nothing checks either; this ticket makes every test through the core interface check both, and ends the breaches of a second copy of a property RFC 5545 allows once and of `METHOD` in a CalDAV resource (`.scratch/freecal-v1/conformance.md`). Runs after 179, whose Store Check it extends, and before 180.

- **The Store Check reads every Event Version** (`store/check.rs`, beside 179's queries, in Rust where SQL can't read a value, by reading each through `event_fields`, the reader of every Event Row since 232): its times and zones, its rule (one FreeCal expands, or none), its excluded dates and its recurrence ID read as FreeCal stores them, and its managed text holds no control character but a tab and line ends. Each violation names the row and the rule it breaks, never the value. The Harness and debug builds run it as 179 runs the rest; 186 adds the Unimplemented Fields.
- **Control characters from an edit:** the core leaves them out of managed text an edit through the core interface brings, as the reader does for a text it reads, so the check above holds for every origin.
- **The writer reads its own text back:** in tests and debug builds, `write_resource` (`ical/write/mod.rs`) reads what it wrote with 175's reader and panics on any RFC Violation. So every test that writes a resource, 187's Sender and ticket 09's export included, checks the text it produced.
- **No second copy of a once-only property:** the reader leaves out a second copy of a property RFC 5545 allows once in a `VEVENT` (a second `DESCRIPTION`, `RRULE`, `UID`, `DTSTART`…), reports it as the RFC Violation `Repeated` as today, and lists the rule in `DROPPED`; it no longer goes into the Unimplemented Fields. The writer writes no such second copy from a tree either (the Local Store is untrusted) and returns each as Left Out. ADR 0017's "What the reader can't represent exactly" follows: its examples of a second `DESCRIPTION` and a second `RRULE` go, and a value form FreeCal doesn't model stays.
- **No `METHOD`** (decided 2026-11-28 with the user): the reader leaves out a `VCALENDAR`'s `METHOD`, which says how a text was sent, not what the Event is (RFC 4791 §4.1 forbids it in a CalDAV resource), and lists the rule in `DROPPED`; the writer writes none from a tree and returns it as Left Out.
- **Untrusted content:** the check's report and the panic name rows, rules and RFC Violations, never stored values.

Spec: "Local Store"; "Untrusted content". ADRs 0017 ("What the reader can't represent exactly"), 0018 ("Where the invariants are recorded"). Layout: "Tables (end state)"; "Seams for `/tdd`", 1 and 2; "By phase", P2, 216.

**Blocked by:** 179, 220

**Status:** done

**Effort:** M

- [x] The Store Check reports an Event Version whose time, zone, rule, excluded dates or recurrence ID doesn't read, or whose managed text holds a control character; a test per kind breaks it by hand and sees it reported
- [x] An edit through the core interface with a control character in the title, Location and description stores it without (test through the core interface)
- [x] `write_resource` reads its text back in tests and debug builds and panics on an RFC Violation; a test feeds it a tree that would break the RFC and sees the panic or the Left Out
- [x] The read-back also compares what it reads with the managed fields and the tree that went in, and panics on a difference; a test feeds it an entry the writer would write but the reader would read differently
- [x] The once-only rule and `METHOD`'s are columns of 220's `PROPERTIES` table, not new matches on property names
- [x] A second `DESCRIPTION`, `RRULE`, `UID` and `DTSTART` in a text read: left out, reported as `Repeated`, listed in `DROPPED`; the Server Texts' check of 175 still passes
- [x] A tree holding a second copy of a once-only property is written without it, and the writer returns it as Left Out
- [x] `METHOD` in a text read: left out and listed in `DROPPED`; one in a tree isn't written and is returned as Left Out; the Server Text with `METHOD:PUBLISH` still passes 175's check
- [x] ADR 0017's "What the reader can't represent exactly" follows, and its "What is in the tree" names `METHOD` among what isn't kept; `.scratch/freecal-v1/conformance.md` strikes items 1 and 2 and the part of item 3 this ticket ends
- [x] Every test through the core interface passes with the checks on

## Comments

- 2026-11-28: From the conformance discussion with the user (not a review), `.scratch/freecal-v1/conformance.md`. The user agreed: the store and the writer conform, the one exception being the content of properties and components FreeCal doesn't manage; a second copy of a once-only property isn't written. The user also agreed that the reader leaves it out, so the Local Store doesn't hold it; strongest con: a broken text's second `DESCRIPTION` is lost at the read already, and a change to it alone on the server is no longer seen. And that the reader leaves out `METHOD`; strongest con: the server whose text carries `METHOD:PUBLISH` gets it removed on FreeCal's next write, and an `.ics` round trip is no longer exact.
- 2026-11-28: From the grilling on `/simplify`'s skipped items (Q2, Q8): blocked by 220, whose table holds the once-only and `METHOD` rules; the read-back compares the round trip too, since the RFC check alone misses an entry the reader reads as a managed field the writer didn't mean.
- 2026-11-30: Started from commit 1f92305.
- 2026-11-30: Built. Decisions, for review:
  - The read-back compares the round trip only when nothing was Left Out; with something Left Out it checks only that the text reads without an RFC Violation. Strongest con: a writer bug in a resource that also leaves something out isn't caught by the comparison.
  - The read-back compares the description's form (`description_html`) too. Strongest con: once 187 sends, a plain description that looks like HTML would make a debug build panic, should the reader judge its form differently.
  - A revision whose calendar level differs from the first's, an absent one included, is now Left Out as `Misplaced`; before, a revision without one was written as if it had the first's, which the reader then gives it.
  - The once-only rule covers `VEVENT` properties only (the managed ones, `DURATION`, and `CLASS`, `CREATED`, `GEO`, `ORGANIZER`, `PRIORITY`, `SEQUENCE`, `STATUS`, `TRANSP`, `URL`), not calendar-level ones such as `PRODID`, which the writer sets itself. Strongest con: a second `CALSCALE` in a tree is still written.
  - A test that breaks an Event Version on purpose names the invariant with `Harness::break_local_store` (`core/tests/support/mod.rs`); the Store Check on drop then expects that one broken and no other, rather than being switched off. Strongest con: ten tests now name an invariant's string, which a rename has to follow.
  - A `SUMMARY` in the tree beside an empty title is still written; only the read-back catches it, which is box 4's test. The writer could leave out any tree entry of a managed property whose field it writes, but the reader puts unreadable copies there on purpose.
- 2026-11-30: Follow-up, not in this ticket: an unreadable `DTEND` is kept whole in the tree by the reader, and the writer, which always writes `DTEND`, now leaves it out as `Repeated`, against `Written.left_out`'s doc. Only `DTEND` is affected: an unreadable `DTSTART` or `RECURRENCE-ID` makes the Event unreadable, `UID` and the text fields always read, and an unreadable `RRULE` leaves no rule for the writer to write beside it. (Corrected 2026-12-01; an earlier wording named `DTSTART`, `UID` and `RRULE` too.)
- 2026-11-30: Seen once and not since: `hostile::its_server_data_is_stored_as_the_server_serves_it` (`core/tests/caldav_first_sync.rs`) failed in one full run under load; it passed alone, three times by file and in two further full runs. The message wasn't captured.
- 2026-11-30: New terms: none. `LeftOut::Repeated` and `once` name the existing RFC term.
- 2026-11-30: Conformance Breaches: ends 1 (`METHOD` reaches CalDAV servers) and 2 (a second copy of a once-only property); narrows 3 (the Store Check reads every Event Version and finds managed text with control characters, which an edit leaves out). None added.
- 2026-12-01: Discussed with the user: the unreadable `DTEND` (option B, the reader leaves it out), decision 3 (the writer is given one Event Version per Occurrence, the round trip starts from the stored side) and decision 6 (a whole `ical:SUMMARY` is never the reader's) go to ticket 238, with an exact read-back on every write. Decision 3 here stays until 238 removes it.
- 2026-12-01: Review of 1f92305..26d86c2.
  - Fixed: the writer found a second copy of a once-only property from a hard-coded list of names it had written (`UID`, `DTSTAMP`, `DTSTART`…) against box 5's "not new matches on property names". It now asks what the component being written already holds (`Lines::holds`, `ical/write/mod.rs`), with the `once` column of the Property Rules as the only rule. Strongest con: the writer now records every property name it writes, a small cost on every line.
  - Fixed: the Local Store's reader of one stored value (`stored`, `store/sql/mod.rs`) repeated the Store Check's (`read_column`); it is built on it now.
  - Fixed: no test edited an Occurrence in a scope with control characters, though `Changes::of` strips them; `an_edit_in_a_scope_stores_its_text_without_control_characters` (`core/tests/recurrence_scopes.rs`) covers this event, this and following, and all events, and fails without the stripping.
  - Declined: an edit drops control characters without telling the user (ADR 0021). The ticket asks for it, and they are not text the user can see; con: a pasted escape sequence vanishes silently.
  - Declined: the title, Location and description are named together in four places (the draft's stripping, the writer, the Store Check, the read-back's parts). Each names them in its own vocabulary (fields, properties, columns); con: a fourth managed text needs four edits.
  - Declined: `if if revision { unlike } else { held }` in `write_resource` reads badly; 238 removes the revision handling it belongs to.
  - Declined: `METHOD` and a dropped `CALSCALE:GREGORIAN` are Left Out as `Misplaced`, which `LeftOut`'s doc defines as "an entry where the reader never puts it", which they are. The writer leaves out any calendar-level property the reader drops, not just `METHOD` (from box 5's table, one rule); con: an `.ics` round trip loses `CALSCALE:GREGORIAN`, which means nothing more than its absence.
  - Declined: `event_versions` is a free function on a `Connection`, not a method of `Store`; the Store Check runs on a `Connection`, as 179's queries do.
  - Declined: the Store Check doesn't read the UID for control characters. The ticket names managed text (title, Location, description); the reader strips them from every text, and FreeCal makes the UIDs it creates; con: a UID broken by hand is found only when a write leaves it out.
  - Declined: the read-back compares only when nothing was Left Out; decision 1 above, which 238 replaces.
  - Follow-up 239: a second `CALSCALE` is still written back (decision 4 above); RFC 5545 allows it once in a `VCALENDAR`. Added to `conformance.md` as item 6.
  - Follow-up 240: the Store Check doesn't compare an Event Version's derived instants (`start_utc`, `end_utc`) with its times. (Fused into 239 with the user, 2026-12-01.)
  - The unreadable `DTEND` written as `Repeated` is 238's, as the comment of 2026-12-01 says.
  - New terms: **stray control** (new term), a control character other than a tab or a line end (`ical::stray_control`, `EventDraft::without_stray_controls`); **managed text** (new term), an Event's title, Location and description together (`MANAGED_TEXT_WITHOUT_CONTROLS`, `store/check.rs`); **read-back** (new term), the writer reading its own text back in tests and debug builds (`read_back`); **Parts** (new term), the named pieces of one Event the read-back compares (`parts`); **once-only rule** (new term), the `once` column of the Property Rules (`ONCE_RULE`).
  - Conformance Breaches: the review adds item 6 (a second `CALSCALE`, not new, found by the review) and ends none; 216's line stands.
