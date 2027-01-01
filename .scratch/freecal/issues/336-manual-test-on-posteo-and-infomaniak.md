# 336: The manual test on Posteo and Infomaniak

**What to build:** Before 0.1.0 is tagged, the installed FreeCal is tried by hand against the two servers it is meant for: Posteo **and** Infomaniak, each with a test calendar of its own, from the `.deb` (28). An earlier first try after phase B (`release-0.1.md`, "Tickets, in working order") finds the surprises; this is the full run. If 207 is postponed, it is taken out of the blockers.

**First: does importing Events with guests send invitations?** A server may send them when it stores an Event with an organizer and attendees (RFC 6638). An agent reads from the code what FreeCal sends for such an import; then an invented Event whose only guest is an address of the user's own is imported and it is watched whether a mail arrives, on both servers. If one does, that is settled before any real export is imported.

**Do the user's own Events trigger it?** The user exports their calendars from Google and names the files. An agent writes a quick throwaway check, not committed, that lists the Events that could make a server send mail: those with an `ORGANIZER` and `ATTENDEE`s, apart by whether the organizer is an address of the user's own (the server may invite the guests) or someone else's (it may send the organizer an answer), and by whether they are past or to come. The check only reads the files and sends nothing; the files, and names and addresses from them, stay out of the repository and the ticket, which gets counts only. Best done before the first try after phase B.

Release: `release-0.1.md`, "The manual test"; US-94 to US-97. ADRs 0019, 0026, 0027.

**Blocked by:** 11, 18, 28, 197, 203, 207, 218, 243, 330, 332, 334, 343

**Status:** ready-for-human

**Effort:** M

**Version:** 0.1

- [ ] Invitations: the code read, the invented Event imported on both servers, the outcome in a comment here
- [ ] The user's Google exports checked for Events that would trigger invitations or answers, the counts in a comment here, and what to do about them settled with the user before the import below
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
