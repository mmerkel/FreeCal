# 336: The manual test on Posteo and Infomaniak

**What to build:** Before 0.1.0 is tagged, the installed FreeCal is tried by hand against the two servers it is meant for: Posteo **and** Infomaniak, each with a test calendar of its own, from the `.deb` (28). An earlier first try after phase B (`release-0.1.md`, "Tickets, in working order") finds the surprises; this is the full run. If 207 is postponed, it is taken out of the blockers.

**First: does importing Events with guests send invitations?** A server may send them when it stores an Event with an organizer and attendees (RFC 6638). An agent reads from the code what FreeCal sends for such an import; then an invented Event whose only guest is an address of the user's own is imported and it is watched whether a mail arrives, on both servers. If one does, that is settled before any real export is imported.

**Do the user's own Events trigger it?** The user exports their calendars from Google and names the files. An agent writes a quick throwaway check, not committed, that lists the Events that could make a server send mail: those with an `ORGANIZER` and `ATTENDEE`s, apart by whether the organizer is an address of the user's own (the server may invite the guests) or someone else's (it may send the organizer an answer), and by whether they are past or to come. The check only reads the files and sends nothing; the files, and names and addresses from them, stay out of the repository and the ticket, which gets counts only. Best done before the first try after phase B.

**Do their times keep their zone?** The same throwaway check counts, per calendar, the Events with a `TZID` FreeCal doesn't know (by the reader's own rules, `iana_zone` in `core/src/ical/read/mod.rs` and the `X-LIC-LOCATION` of its `VTIMEZONE`), with each such `TZID`; those with only one of start and end floating; and those with both floating, which get a Pinned Zone. It also counts the Occurrences for which a file holds two Exceptions with equal `SEQUENCE` (ticket 348, planned for 0.4), and the Events with a Repeat Rule FreeCal can't expand (`rule::imported`, `core/src/event/rule.rs`), which it shows only once (ticket 350, planned for 0.4). An edit in FreeCal, of the title too, makes the times of the first two floating on the server (ticket 346, planned for 0.4). If there are any, settle with the user before the import whether 346 moves into 0.1; the same for 348 and 350. Only the counts and the unknown `TZID`s go into the ticket.

Release: `release-0.1.md`, "The manual test"; US-94 to US-97. ADRs 0019, 0026, 0027.

**Blocked by:** 11, 18, 28, 197, 203, 207, 218, 243, 330, 332, 334, 343

**Status:** ready-for-human

**Effort:** M

**Version:** 0.1

- [ ] Invitations: the code read, the invented Event imported on both servers, the outcome in a comment here
- [ ] The user's Google exports checked for Events that would trigger invitations or answers, the counts in a comment here, and what to do about them settled with the user before the import below
- [ ] The same exports checked for Events with an unknown `TZID` or floating times, for two Exceptions of one Occurrence, and for rules FreeCal can't expand, the counts in a comment here; if there are any of ticket 346's, 348's or 350's, whether it moves into 0.1 settled with the user
- [ ] Posteo: creating, editing, moving and deleting, single and recurring, from FreeCal and from the other side (its web page or a phone), and offline
- [ ] Infomaniak: the same
- [ ] "Save, sync, reopen the editor" on both: if the server rewrites the Event and the editor then says "was changed meanwhile", that is fixed in 0.1
- [ ] "Save, sync, Ctrl+Z" on both: a blocked Undo is accepted in 0.1 and noted in ticket 338
- [ ] A Google export imported into each test calendar
- [ ] A calendar that stays on Google subscribed to by its secret address, and refreshed
- [ ] The installed FreeCal and FreeCal Dev run beside each other, and FreeCal starts at login
- [ ] What was found is a ticket each; those that block the release are done

## Comments

- 2026-12-31: written in session 3 of `.scratch/release-0.1-work-plan.md`.
- 2027-01-01 (with the user): the check of the user's own Google exports added. The agent asks the user for the files when part B is done.
- 2027-01-01 (with the user): the check for unknown `TZID`s and floating times in the Google exports added, from ticket 346.
- 2027-01-01 (with the user): the count of two Exceptions for one Occurrence added, from ticket 348.
- 2027-01-01 (with the user): the count of rules FreeCal can't expand added, from ticket 350.
- 2027-01-01: the user's two Google exports (work and private, as of that day) checked with a throwaway script that only read them. Counts, work / private:
  - Events 3480 / 1421, Exceptions 234 / 62.
  - With guests other than the user: 1 / 0, past, the user the organizer. With the user as the only guest and no organizer: 1 / 0, past. With someone else as organizer: none. **Decided by the user:** the work export is imported from a copy without that Event's guests and organizer, marked "MODIFIED" in its file name; the user has its place. An export made anew has them again.
  - Unknown `TZID`s, floating times, Occurrences with two Exceptions: none, so 346 and 348 stay in 0.4.
  - Repeat Rules FreeCal can't expand: 2 / 1. In each the `UNTIL` lies before the Event's own start, so it happens once, as FreeCal shows it; 350 stays in 0.4.
  - Exceptions whose Recurring Event isn't in the file: 0 / 5, past, left from an import into Google in 2017. Each is imported as an Event of its own and shown on its date.
  - Both files (the work one as the copy) imported into throwaway Local Stores through the core interface: 3480 / 1426 Events, none left out.
- 2027-01-01 (coordinator): the second and third box stay unticked until the user has seen that nothing is left to settle before the import.
