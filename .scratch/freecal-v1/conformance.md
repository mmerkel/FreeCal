# Conformance Breaches

The open Conformance Breaches (`GLOSSARY.md`, Internals; the rule is `CODING_STANDARDS.md`, "Conformance"): ways the Local Store can hold a value its readers can't read, or a writer can produce text that breaks RFC 5545 or RFC 4791. The content of properties and components FreeCal doesn't manage, kept in the Unimplemented Fields as received, is the one exception; what they keep of a managed property is not.

Every ticket's comment has a `Conformance Breaches:` line (`docs/agents/redesign-tickets.md`, "Finishing"). A ticket that adds a breach adds a line here; one that ends a breach strikes its line and names itself. Most severe first. Started 2026-11-28 from a review of the redesign plan, tickets 175 and 176.

## Open

3. **The Local Store doesn't enforce that its fields read.** No `STRICT` tables and few `CHECK`s, so a value that doesn't read is found only when read; since 226 every stored value is read through one reader (`stored`, `core/src/store/sql/mod.rs`) that stops FreeCal on one that doesn't read, where rows of the wrong type were skipped (`readable`) and values failed, defaulted or were skipped depending on the field (narrowed in 229 for an Event's stored times and rule and an Unsent Change's recurrence ID, in 226 for every other stored value). Since 216 the Store Check reads every Event Version's fields through that reader and finds managed text with control characters, which an edit leaves out as the reader does; it runs in tests and on every commit of a debug build, not on a user's. Since 238 it also writes each UID's current Event Versions and reads them back exactly (`event_versions_read_back`), with empty trees until 186, and finds a carriage return in managed text (narrowed in 238). Ends in 178 (`STRICT`, flag `CHECK`s; done in 178 for `event_version` and `snapshot`, the other tables stay loose), 186 (the tree) and 210 (Google's reader).
5. **Google** (210, 214): a recurrence ID "as obtained" would put RFC 3339 forms beside iCalendar ones; a neutral name's value must be valid in both formats; exported `google:` entries need valid `X-` names and values. Ends in 210 (the iCalendar form, one value form per neutral name) and 214 (`X-GOOGLE-` names, escaped text).
6. **A second `CALSCALE` is written back.** 216's once-only rule covers a `VEVENT`'s properties; RFC 5545 allows `CALSCALE` once in a `VCALENDAR` too, and the reader keeps a second one other than `GREGORIAN` in the tree's calendar level, which the writer writes back. Found in 216's review; ends in 239.

## Accepted

- The content of properties and components FreeCal doesn't manage (an `X-` property's value, a `VALARM` without `ACTION`) is kept as received and written back unchanged.

## Not dealt with for now (agreed 2026-11-28)

- **`SEQUENCE` is never raised** (RFC 5545 §3.8.7.4); ticket 126 decides who raises it.
- **A `TZID` without its `VTIMEZONE`** in the Unimplemented Fields, when the text read lacked it, is written back so.
- **An export of a whole Calendar** (ticket 09) takes the content outside the Events from its first Event only; an `X-WR-TIMEZONE` there changes how FreeCal's own import reads the other Events' UTC times.

## Ended

- ~~**`METHOD` reaches CalDAV servers.** The reader keeps the content outside the Events under `ical:VCALENDAR`, `METHOD` included (one of the Server Texts holds `METHOD:PUBLISH`, as Google's exports do); from 187 the writer puts it into a CalDAV resource, which RFC 4791 §4.1 forbids. An import or a move from a Local Calendar brings it to a server.~~ Ended in 216: the reader leaves it out and lists it in `DROPPED` (`VCALENDAR.METHOD` in `PROPERTIES`, `core/src/ical/mod.rs`); the writer writes none from a tree and reports it Left Out.
- ~~**A whole entry of a managed property is written beside its field.** An unreadable `DTEND` was kept in the Unimplemented Fields beside the stored end, and a whole `ical:SUMMARY` (or another managed property's) was written beside the managed field, an empty title included.~~ Ended in 238: the reader leaves out every managed property it can't read but the Kept Whole ones (`RRULE`, `EXDATE`; `UNREADABLE_RULE` in `DROPPED`), and the writer leaves out any other whole entry of a managed property and reports it Left Out.
- ~~**A second copy of a once-only property** (`DESCRIPTION`, `RRULE`, `UID`, `DTSTART`…) is kept in the Unimplemented Fields and written back beside the managed one (176's review).~~ Ended in 216: the once-only rule is a column of `PROPERTIES`; the reader leaves out every copy after the first, reports it `Repeated` and lists it in `DROPPED`; the writer writes none and reports it Left Out (`LeftOut::Repeated`).
- ~~**A stored rule not in RFC 5545's form is written out.** One with an empty or repeated part, or a signed `COUNT` or `INTERVAL`, built and was written as stored.~~ Ended in the review of 232: `RepeatRule::build` refuses it (`Rule::well_formed`, `core/src/event/rule.rs`).
- ~~**A combination can contradict itself.** A Server Event Merge, or an Undo that combines, takes the times from one side and the Unimplemented Fields from the other, though some entries belong to the times: unknown parameters of `DTSTART` or `RECURRENCE-ID` (`RANGE`), a rule FreeCal can't expand with its `EXDATE`s, a kept `VTIMEZONE`. The result can hold two `RRULE`s, or excluded dates that don't match the rule. Ends in 177: the entries of a managed property belong to its field's group, so they are taken with it; 180, 181 and 198 combine through 177 (decided 2026-11-28).~~ Ended in 177: `entry_group` (`core/src/comparison/mod.rs`) gives each entry of a managed property its field's group, so a combination takes them together.
