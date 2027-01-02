# 333: Subscribed Calendars: fetching and storing

**What to build:** The core of Subscribed Calendars (`GLOSSARY.md`): a Calendar read from an iCal address, the one Calendar of an ICS-feed Account, always read-only. The window's part is 334.

- **Adding** (a call of its own on the core interface): takes an address, `https://`, `http://` or `webcal://` (read as `https://`), fetches it, and stores the Account with its Calendar only if the answer is a readable iCalendar text. The name is the text's `X-WR-CALNAME`, else the address's host; the user can rename it like any Calendar. The Events come with its First Sync (194). An address already subscribed is refused.
- **The address is a secret:** a secret iCal address works like a password. It is kept in the keyring only, under the Account, and is never in the Local Store, the Log, an error text, a Sync Error or the types' debug output. Errors name the Calendar. That includes the HTTP library's errors and the address a redirect leads to. A locked or missing keyring is a Sync Error, as for a CalDAV password.
- **Refreshing** is an Incoming Sync that is always a Full Fetch: hourly on the Sync Scheduler, and by "Sync now". The feed's ETag and `Last-Modified` are sent along, and "not modified" ends it without a Snapshot. The text goes through the reader an import uses, then 189's plan and writer, one Incoming Sync Snapshot. The server's marks move as for any server Calendar, so nothing ever differs and nothing is sent. What a repeated UID or an unreadable Event in a file does is the import's rule.
- **A failed refresh keeps the last Events** and gives a Sync Error: no answer, an HTTP error, a text that isn't an iCalendar text (a login page), one cut off before its end, or one past the size limit an import has. A readable text without Events empties the Calendar, as the feed says so. A removed Event is deleted, its History stays.
- **Read-only for good:** the core refuses every change, and an import or a move into it, as for a Read-only Calendar, and the read-only mark can't be removed. Steps in it are none of the user's, so Undo never meets it.
- **Feeds that change their Event IDs at every download** aren't handled: every refresh deletes and creates all Events. Ticket 337.
- **Schema:** `account.provider`'s `CHECK` (243) takes `ics_feed`; the feed's ETag, `Last-Modified` and the last fetch in a table of the Provider's own, `STRICT`, as CalDAV has. In the baseline (63).
- **Backups** leave Subscribed Calendars out: 11 names the Providers it backs up. A test holds it here.
- **Tests** use a small HTTP server of the test's own, as a feed is one file.

Release: `release-0.1.md`, "What 0.1 includes"; "Untrusted content"; "Sync engine". ADRs 0019, 0021, 0023, 0027.

**Blocked by:** 194, 243, 361, 363, 364

**Status:** ready-for-agent

**Effort:** M

**Version:** 0.1

- [ ] An address is added only if it answers with a readable iCalendar text; the Calendar is stored read-only and fills with its First Sync
- [ ] The address is in the keyring only: a test searches the Local Store's file, the Log and every error text after a failure of each kind, a redirect included
- [ ] Refreshed hourly (controllable clock) and by "Sync now"; "not modified" and an unchanged feed make no Snapshot; new, changed and removed Events are one Incoming Sync Snapshot
- [ ] Each failure keeps the Events and gives a Sync Error; the next good refresh ends it
- [ ] Every change, import and move into it is refused by the core, and so is removing its read-only mark
- [ ] No Backup is taken of it
- [ ] Removing the Account removes the Calendar and its address from the keyring
- [ ] The Store Check passes after every scenario; the types are regenerated; the hostile test Event read from a feed injects nothing

## Comments

- 2026-12-31: written in session 3 of `.scratch/release-0.1-work-plan.md`.
- 2027-01-01, the user: `http://` addresses stay allowed here, though CalDAV Accounts refuse them (343); the window warns (334). No change to this ticket.
- 2027-01-02, with the user (architecture review before part C): the feed is an `AccountServer` without the sending part (364), fetches through `core/src/http.rs` by the rules for a secret address (363), whose small test server it uses, and settles each UID through `SettledUid` (361), so an Event in several versions follows the import's rule.
