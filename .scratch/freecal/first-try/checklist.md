# The first try against Posteo and Infomaniak

After part B of 0.1 (`../release-0.1.md`), by hand, in FreeCal Dev (`npx tauri dev`). The full run is ticket 336, later and from the `.deb`. Short of time: 1, 2, 3, 6, 9, 10 and 12 on both servers.

## Setup

- [ ] A new, empty test calendar on each server, made in its web page
- [ ] The phone shows both (Business Calendar probably needs DAVx⁵ or similar to sync them). Force a sync there before judging a result

Offline: `nmcli networking off`, then `on`. The other side is then the phone on mobile data, as the PC's browser is offline too.

After each test, compare FreeCal, web and phone, and open the Event's History in FreeCal: "Changes from the server" after an edit of your own means that the server rewrote it.

| | Posteo | Infomaniak |
|---|---|---|
| Address to try | `https://posteo.de:8443` | `https://sync.infomaniak.com` |
| Username | full email address | the short one, like `AB12345` |
| Password | the normal one; "additional account protection" reportedly blocks CalDAV | an application password if 2FA is on |

If an address fails, note the error text, then try the full one from the web page.

## Tests

P = Posteo, I = Infomaniak.

| # | Do | Expected | P | I |
|---|---|---|---|---|
| 1 | Add the Account, first with a wrong password | "the server didn't accept the username and password"; then all calendars are offered. Add only the test one | | |
| 2 | Before adding it, create a single, an all-day and a weekly Event on the web | All three on the right days and times | | |
| 3 | Create in FreeCal: title `Zoë, "Test"; 50% \ 🎉`, a location, a three-line description with a link | Arrives unchanged | | |
| 4 | Create an all-day Event over 3 days | Exactly 3 days on web and phone | | |
| 5 | Edit the title, drag to another day, resize, delete; sync after each | Each arrives | | |
| 6a | Create a weekly Event, 10 times, starting in early March 2027 | The same local time after the clock change on 28 March | | |
| 6b | Move one Occurrence ("This event"), delete another | Only those two change | | |
| 6c | Title from the 6th on ("This and following events"), then the location for "All events" | No duplicates, no returned Occurrences | | |
| 7a | Test 6 from the web, then from the phone | The same in FreeCal | | |
| 7b | On the web or phone: an Event on every 2nd Wednesday of the month | On the right dates | | |
| 8 | On the phone: an Event with a reminder, a colour and the time zone New York. In FreeCal change only its title | Reminder, colour and zone survive. Note any warning in the Event's details | | |
| 9 | Change an Event, save, sync, reopen the editor. Again, reopening and typing at once | No "was changed meanwhile"; otherwise a bug to fix in 0.1 | | |
| 10 | Save, sync, Ctrl+Z: after creating, editing and deleting | Undone. "Can't undo: … was changed on the server since" is accepted in 0.1: note it in ticket 338 | | |
| 11 | Offline: create, edit, move and delete one Event each; quit, "Quit anyway"; online, start again | The dialog names the unsent changes; all four arrive once | | |
| 12a | FreeCal offline: title here, location of the same Event on the phone | The phone's version, whole. No toast yet (ticket 332) | | |
| 12b | Edit here, delete on the phone | Deleted | | |
| 12c | Delete here, edit on the phone | The phone's version is back | | |
| 12d | Occurrence 2 of a series here, Occurrence 4 on the phone | Both kept. If not, repeat with the web page: some phone apps rewrite the whole series | | |
| 13 | Move a single and a recurring Event with an Exception to the other server (the editor's Calendar field), and back | Each exists once, with its Exception | | |
| 14 | Import `thirty-events.ics`, sync, Ctrl+Z | "Paused: 30 events would be deleted on the server."; still on the web until "Send". Blocked if 10 was | | |

## Invitations (ticket 336, first box)

Don't import the real Google exports before this is settled.

1. Copy `one-guest-posteo.ics` and `one-guest-infomaniak.ics` out of the repository, and edit only the copies, so that no address is committed.
2. In each, replace `account@example.org` with the address of that Account, and `guest@example.org` with a second address of yours that belongs to neither Account.
3. Import each into its test calendar and sync. Does a mail reach the second address (spam too)? P: … I: …
4. Delete the Event on the web, as FreeCal shows it read-only once it is synced. Does a cancellation arrive? P: … I: …

## Found

For each: server, test number, time, exact text, and the lines of the Log (`~/.local/share/io.github.mmerkel.FreeCal.Dev/logs/`). No addresses or calendar content of yours.
