# FreeCal

A desktop calendar app for one local user that brings together calendars from several Google, CalDAV and ICS sources in one ergonomic view.

## Language

**Provider**:
A kind of calendar service FreeCal can talk to, such as Local, Google, CalDAV or ICS feed. Local means the Calendars live only on this computer, with no server.
_Avoid_: Backend, service, source type

**Account**:
One configured source of Calendars, belonging to exactly one Provider: a Google login, a CalDAV server with credentials, a single ICS feed URL, or the Local Account.
_Avoid_: Source, subscription, connection, profile

**Local Account**:
The single built-in Account of the Local Provider, present from the start and not removable; it holds all Calendars that live only on this computer.
_Avoid_: Offline account, default account

**Calendar**:
A named collection of Events inside an Account. An ICS-feed Account has exactly one Calendar.
_Avoid_: Feed, list, collection

**Available Calendar**:
A Calendar that a server Account offers but that the user hasn't added to FreeCal. FreeCal stores nothing for it and doesn't sync it. It appears only in "Manage Calendars…". Adding it makes it a Calendar in FreeCal; removing a Calendar from FreeCal makes it available again.
_Avoid_: Subscribe/unsubscribe (for adding or removing; a Subscribed Calendar is something else), unsubscribed calendar, hidden calendar (a hidden Calendar is added and syncs, just not shown)

**Read-only Calendar**:
A Calendar marked read-only in FreeCal, by the user or, when it is added, by FreeCal because its server doesn't allow changes. The user can't change its Events in FreeCal. It has no Unsent Change and no open Conflict: setting the mark puts the server's version in place of the user's where they differ and ends the open Conflicts with it, after a confirmation that counts them. A Calendar whose server refuses changes but that isn't marked is writable, and its changes wait under a Sync Error. Every other Calendar is writable.
_Avoid_: Locked, view-only, subscribed calendar (a Subscribed Calendar is only one kind)

**Subscribed Calendar**:
A Calendar that FreeCal reads from an iCal address and can never change: the one Calendar of an ICS-feed Account, always a Read-only Calendar. The sidebar lists it under "Subscriptions". Planned for 0.1.
_Avoid_: ICS calendar, web calendar, external calendar

**Event**:
A single entry in a Calendar.
_Avoid_: Appointment, entry, item

**Recurring Event**:
An Event with a Repeat Rule, taken as a whole: its rule, its Occurrences and its Exceptions. An Exception without a Recurring Event (gone, not yet arrived, or the UID's Event doesn't repeat), or whose Recurring Event has a rule FreeCal can't read, is an Event of its own. One that names none of its Recurring Event's Occurrences still belongs to it (ADR 0022).
_Avoid_: Series, repeating event, recurrence

**Location**:
Where an Event happens, as free text: an address, a room or a video-call link.
_Avoid_: Place, venue

**Occurrence**:
One dated appearance of a Recurring Event.
_Avoid_: Instance, repetition

**Exception**:
An Occurrence that was changed on its own, differently from the rest of its Recurring Event. A cancelled Occurrence is an Excluded Date instead.
_Avoid_: Override, modified instance, detached occurrence

**Display Time Zone**:
The time zone in which FreeCal currently shows Events; the system time zone unless the user overrides it. New Events get it by default.
_Avoid_: Local time, current time zone, home time zone

**Event Time Zone**:
The time zone an Event's times are given in, such as 9:00 in Europe/Berlin. Every Event with a time of day has one; all-day Events have none.
_Avoid_: Original time zone, floating time (FreeCal has none)

**Floating Event**:
An Event whose times have no time zone. Planned (tickets 247 to 251): until then FreeCal gives one that arrives a Pinned Zone.

**Calendar Time Zone**:
The time zone a Calendar gives its new Events: the server's where it has one, otherwise the system's when the Calendar is added. Planned (ticket 247).

**Edit zone**:
The time zone in which the editor shows an Event's times and the user types them; never stored with an existing Event. Planned (ticket 247).

**Calendar's Pinning Zone**:
The zone a Calendar's setting gives its Floating Events. Planned (tickets 247 to 251).

**Editor Notice**:
A strip at the top of the editor, above the fields, that tells the user something about the Event being edited and offers its choices: that the Event changed meanwhile, that it was deleted meanwhile, or that it is in an open Conflict. The draft stays editable below it. Where the user has to choose between their draft and a change made meanwhile, part by part, the Field Group Comparison asks, not the Notice. Planned (tickets 291 and 205).
_Avoid_: Banner, editor warning

**FreeCal Dev**:
The app that a build from the repository makes, beside the installed FreeCal, with its own Local Store, keyring entries, name and icon.
_Avoid_: Development version, debug build, test app

## Storage

**Local Store**:
The one place on this computer where FreeCal keeps everything it knows: the local copy of every Calendar, the changes not yet sent, the Calendar History and the settings.
_Avoid_: Database, cache, local copy

**Log**:
A text file in which FreeCal notes, for troubleshooting, what it skipped or couldn't do, such as a server resource it ignored, where nothing else reports it (ADR 0021). Nothing in FreeCal reads it back, and it is not the Calendar History.
_Avoid_: Diagnostic log, debug log

## Sync

**Conflict**:
An Event changed differently in FreeCal and on the server in the same part (its time, its length, its title, Location, description, or the fields FreeCal doesn't show), deleted on one side and changed on the other, or changed in how its Occurrences repeat on one side and in that or its Occurrences on the other. FreeCal shows the server's version of the whole Event, combines nothing of it, sends nothing of it, and keeps the user's; the Conflict stays open until the user resolves it, until the server comes to match the user's version, or for 90 days at most (Conflict Expiry). One Event in one Calendar has at most one open Conflict. Changes to different parts are combined instead, in a Server Event Merge, and are no Conflict. Planned as so worded (tickets 190, 199, 191 and 205).
_Avoid_: Collision, sync error

**Server Version**:
The Events a server holds for one Calendar and UID, the Recurring Event with its Exceptions, as FreeCal reads them; empty when the server deleted them. In a Conflict it stands against the User's Version, shown as "Server version".
_Avoid_: Remote version, their version, server copy

**User's Version**:
The Events FreeCal holds for one Calendar and UID, with the Unsent Changes, whether from an edit, an import or an undo. In a Conflict it stands against the Server Version, shown as "Your version".
_Avoid_: Local version (Local is for Local Accounts and Calendars), mine, client version

**Last Agreed Version**:
The last Server Version that FreeCal and the server both held for one Calendar and UID, before either side changed it: the version with the server's mark, against which an Incoming Sync tells what each side changed. A Conflict keeps it, to compare the user's version with the server's for as long as it is open.
_Avoid_: Common version, common reference version, base version, ancestor, original

**Resolution**:
How the user ends a Conflict: by choosing, part by part, between the server's version and theirs (the Field Group Comparison), by marking its Calendar read-only, or by any change of theirs to the Event, a Restore Version among them. FreeCal keeps the resolved Conflict for as long as its Incoming Sync Snapshot. A Conflict that ends because the server came to match the user's version, or by Conflict Expiry, ends without one.
_Avoid_: Merge (a Server Event Merge ends no Conflict), Automatic Resolution, conflict decision

**Conflict Expiry**:
The end of a Conflict left open for 90 days, when its Incoming Sync Snapshot is dropped: the server's version, already current, stays, and the User's Version, its changes that didn't clash included, is gone for good with that Snapshot. Until then the Conflict says until when the user's version is kept; when it happens, a toast names the Conflicts it ended (ADR 0019).
_Avoid_: Timeout, automatic resolution (a Resolution is the user's)

**Unsent Change**:
A change to an Event in a writable server Calendar that FreeCal has made in the Local Store but not yet sent to the server: the user's current version of the Event differs from the one the server holds. Each counts once per Event, however often it changed meanwhile, and a change taken back, by an Undo or by hand, is none, unless it was sent and the answer lost: the server may hold it, so it counts until the next sync has looked. No list of them is kept: they are what differs between the two Current-Version Marks, or from the version of an Unconfirmed Sent Change.
_Avoid_: Pending change, queued change, outbox entry

**Sync Error**:
A problem that stops an Account or Calendar from syncing and isn't about a specific Event's content, such as an expired login, a server refusing a request or refusing all changes to a Calendar (writes refused). Being offline is not a Sync Error, nor is a Calendar being Paused.
_Avoid_: Sync failure, error state

**Sync Status**:
The current sync state of one server Account or one of its Calendars (the Local Account and its Calendars have none): Syncing, Synced, Offline (its server can't be reached at the network level), Paused (only a Calendar: the Mass-Change Guard holds its changes back until the user decides) or Sync Error.
_Avoid_: Connection state, health

## Safety

**Entry Version**:
One Event Entry at one moment: the fields FreeCal manages and its Unimplemented Fields and, for an Exception, its recurrence ID. Once stored it never changes; a change to the Event Entry makes a new one, and an Undo brings back an earlier one (ADR 0020).
_Avoid_: Event Version, Version (on its own), revision, snapshot (a Snapshot is a whole Calendar's state)

**Undo**:
A Snapshot made by Ctrl+Z that takes back one earlier Snapshot, whole: what that Snapshot changed goes back to how it was before, and changes made since are combined with it. Where something it takes back was changed since in the same part, it asks first, part by part (the Field Group Comparison); an Event in a Calendar that is read-only or removed is left out and named. A redo takes back an Undo the same way. An Undo that finds everything as before still counts as a step. Planned as so worded (tickets 312, 313 and 317).
_Avoid_: Reverting Undo, revert (Revert Change is an action of its own), rollback

**Undo History**:
What Ctrl+Z and Ctrl+Shift+Z step through, read from the Calendar History, newest first across all Calendars, passing over what the server brought in: Ctrl+Z takes back the newest of the user's own steps not yet taken back (a change, an import, a restore, a redo); Ctrl+Shift+Z takes back the newest Undo not yet taken back, until the user's next change. Ctrl+Z right after a redo takes back that redo. Steps only in Calendars marked read-only aren't in it until the mark goes. A restart doesn't reset it.
_Avoid_: Session Undo, undo stack, History (on its own: an Event's History)

**Undo Step**, or **step** where nothing else could be meant:
The one earlier Snapshot that an Undo or a redo takes back, whole. It is blocked when it can't be taken back now: nothing is written, a toast says why, and it stays the next one. It is passed over while all its Events are in Read-only Calendars: Ctrl+Z goes on to the next older one.
_Avoid_: Undo entry, undo action

**Restore Version**:
The action in An Event's History that makes one of its earlier versions current again, whole, the Recurring Event with all its Exceptions, in the Calendar it is in now, over every later change without asking. It is a change of the user's, sent like any and taken back by Ctrl+Z. It also restores the user's version of an Event in Conflict, or the version before a Server Event Merge.
_Avoid_: Undo this Event, rollback, restore mine

**Revert Change**:
The action in the Calendar History that takes back what one Snapshot changed, the server's included, and keeps what came after: computed as an Undo, always asking first in the Field Group Comparison, and made as a change of the user's, which Ctrl+Z takes back.
_Avoid_: Undo (Ctrl+Z's), undo this change, rollback

**Mass-Change Guard**:
The safeguard that pauses a Calendar and asks the user before one Outgoing Sync deletes or changes an unusually large number of its Events on the server.
_Avoid_: Circuit breaker, sync limit

**Backup**:
A periodic full `.ics` copy of a Calendar, kept locally as a last resort.
_Avoid_: Snapshot (a Snapshot is a state in the Calendar History), dump, export (an export is user-initiated)

**Target Calendar**:
The existing Calendar that one source of an import or a restore goes into: an `.ics` file, or one Calendar's Backup. A source without one is left out.
_Avoid_: Association, mapping, destination

**Snapshot**:
The state of every Calendar's Events at one moment, as the Calendar History keeps it. Each change makes a new one from the one before: an action of the user (Restore Version and Revert Change among them), an import, a restore, an Undo, a redo, what an Incoming Sync brings in (an Incoming Sync Snapshot, with a Server Event Merge or a Server Event Replacement for each Event both sides changed), or "Stop waiting and mark read-only". A step that changes several Calendars together, such as a move, is one Snapshot. A read is named by the Snapshot it was made at and by what read it, e.g. the grid's Snapshot, the details' Snapshot, the editor's Snapshot (the details' when the editor opened), the Scope Prompt's Snapshot.
_Avoid_: Commit, version (on its own), backup (a Backup is a file), Read Snapshot, Grid Snapshot

**Calendar History**:
The line of Snapshots of all Calendars together, each arisen from the one before.
_Avoid_: History (on its own: an Event's History), undo history (the Undo History is what Ctrl+Z steps through), log

**An Event's History**:
One Event's versions as its details show them, read from the Calendar History, newest first: for each Snapshot that changed the Event, when it was made, what made it, and the Field Groups that changed with their old and new values. An Exception's continues with its Recurring Event's from before the Exception existed. It reaches back 90 days at most, its oldest line reading "since before <date>". Each earlier version offers Restore Version (planned).
_Avoid_: Event log, change list, History (on its own)

## Internals

Terms for the code and the ADRs, never shown to the user. Each needs the user's agreement before it is used (see `CLAUDE.md`).

Event keeps its meaning from the Language section: a Recurring Event with its Exceptions is one Event. One of its parts with an ID of its own is an Event Entry. Older text here and in the ADRs also says Event where it means an Event Entry.

**Event Entry**, or **Entry** where nothing else could be meant:
One single Event, one Recurring Event without its Exceptions, or one Exception, as a user would tell them apart. Its ID stays for its whole life, also when it is deleted, and is never given out again. It never changes its Calendar or UID, nor whether it is an Exception; its content is in its Entry Versions. A row of the table `event_entry`; the view `current_entry_version` shows the user's current Entry Version of each Event Entry that has one.
_Avoid_: Event Instance (an instance is an Occurrence in iCalendar and Google Calendar), Event Component (what a file or a server holds), Event Row, exception ID

**Status Mark**:
The coloured badge showing a status (`src-tauri/icons/src/mark-<status>.svg`): the overall one in the window's status indicator and on the tray icon's calendar, and an Account's or a Calendar's own on its line in the sidebar.
_Avoid_: Badge, overlay, status icon

**Pause mark**:
The Status Mark of a Calendar paused by the Mass-Change Guard, on its line in the sidebar. It is a button: it opens the dialog with the numbers and "Send".
_Avoid_: Pause button, pause badge

**Unsent Mark**:
The hourglass on an Event, and on its Calendar's line in the sidebar, while the Event has an Unsent Change.
_Avoid_: Pending icon, dashed outline, unsent count

**Entry Version Span**, or **Version Span** for short:
A stretch of the line during which an Entry Version was the user's version, from the Snapshot with which it became it to the Snapshot with which it stopped, or still open. An Entry Version can have several, as when an Undo brings it back. Goes with the Snapshot that ends it (table `entry_version_span`).
_Avoid_: Stretch, lifetime, interval

**Loaded Event**:
An Event read from the Local Store as one value, a Recurring Event together with its rule and Exceptions (`event::Loaded`).
_Avoid_: Opened event, full event

**Managed Field**:
One of the fields of an Event that FreeCal manages, such as the title, as opposed to an Unimplemented Field.

**Unimplemented Fields**:
What a server holds about one Event beyond the fields FreeCal manages, such as alarms, attachments, custom properties and unknown parameters. FreeCal keeps them without showing them. They form a tree; one node at its top is an **Unimplemented Field**.
_Avoid_: Entry (that is an Event Entry), unknown fields, unmanaged fields, not-yet-implemented fields, server data (on its own)

**Round-trip check**:
The comparison of a fetched CalDAV resource with what FreeCal would write back for it, made in memory at each fetch (ADR 0017).
_Avoid_: Write check, validation

**Round-Trip Loss**:
A part of a CalDAV resource that FreeCal wouldn't write back as the server holds it, found by the round-trip check. The Log names it, and the Event's details say that there is one.
_Avoid_: Data loss, dropped field

**Lost time zone**:
A Round-Trip Loss: a time of an Event that FreeCal would write without the time zone it came with.
_Avoid_: Unknown time zone (the zone itself, which FreeCal doesn't know)

**Conformance Breach**:
A way a change lets the Local Store hold a value its readers can't read, or lets a writer produce text that breaks RFC 5545 or RFC 4791 (`CODING_STANDARDS.md`, "Conformance"). The content of properties and components FreeCal doesn't manage, kept as received, is the one exception. The open ones are listed in `.scratch/freecal/conformance.md`.
_Avoid_: Violation (an RFC Violation is one the reader notices in a text it reads), RFC breach

**Local Store Malfunction**:
A value in the Local Store its readers can't read although the readers and the Store Check let none in: a bug, unlike a Conformance Breach, which is a known gap a ticket ends (ADR 0021).
_Avoid_: Corruption (SQLite's own damage to the file), broken store, Conformance Breach

**Log Level**:
How severe a line of the Log is: `error` where FreeCal broke a rule of its own, `warn` where it couldn't do what the user or a server would expect and went on, `info` where something outside FreeCal broke a rule and FreeCal dealt with it in full (ADR 0021).
_Avoid_: Severity, log priority

**Incoming Sync Snapshot**:
The Snapshot in which an Incoming Sync takes in what it fetched from one Calendar. The server's versions of Events only the server changed, or in Conflict (a Server Event Replacement), become current; those of Events merged are taken in beside the combination, which becomes current instead (a Server Event Merge). Revert Change can take it back, and Restore Version one Event's part of it. A First Sync's takes in everything. Ctrl+Z passes over it.
_Avoid_: Server Intake, Join, pull, fetch (both name the Incoming Sync)

**Full Fetch**:
An Incoming Sync that fetches every resource of a Calendar and compares it with the versions carrying the server's mark, because no sync token or ETags say what changed: a First Sync, one after the server reset its sync token, and every Incoming Sync of a server without ETags; also a Mark Reconciliation. On a server that gives ETags but never a sync token, only the First Sync is one: later Incoming Syncs compare the ETags of the whole listing.
_Avoid_: Initial load, resync, full sync

**Mark Reconciliation**:
A Full Fetch run because a Calendar's last Full Fetch is more than a week old, to check the server's Current-Version Marks against what the server holds.
_Avoid_: Resync, consistency check, audit

**Server Event Replacement**:
What an Incoming Sync Snapshot does to one Event that both sides changed differently: the Server Version takes the place of the User's Version whole, nothing of the two combined, and nothing of the User's Version is sent. Where either side changed the Recurring Event itself, its Excluded Dates included, that is the Recurring Event with every Exception; where only Exceptions changed, it is only each Exception that both changed, unless an Event Entry would then be needed for two Occurrences. The User's Version ends and stays in the Event's History. Until Server Event Merges and Conflicts are built, it also replaces what could be combined, and no Conflict is recorded (ADR 0027).
_Avoid_: Override (an Exception's name elsewhere), merge, auto-merge, resolution (the Resolution is the user's)

**Conflict Event Entry**:
One Event Entry of a Conflict, found on either side or in the Last Agreed Version, with that Last Agreed Version, if there is one: a row of `conflict_event_entry`. A Conflict on a Recurring Event has one per Event Entry of its UID.
_Avoid_: Conflict row, conflict entry

**Server Event Merge**:
What an Incoming Sync Snapshot does to one Event that both sides changed without a Clash: it takes their combination, each part from the side that changed it. No Conflict: it is sent like any change. Restore Version of the version before it, from the merge's toast, brings back the User's Version without the server's change. Short form: Merge.
_Avoid_: Automatic Resolution, auto-merge, merge (lowercase: a Snapshot with two parents, `design/snapshot-tree`)

**Field Group**:
One of the parts an Event or an Occurrence is compared by where both sides changed it: the duration (the length, the end's time zone, all-day), the title, the Location, the description, each with the Unimplemented Fields that belong to it, and one group for the Unimplemented Fields that belong to none. The start, its time zone, all-day and the Repeat Rule aren't one: they make the Occurrences, compared as one (a Repeat Rule Clash where both sides changed them). Changes to different Field Groups are combined; changes to the same one are a Clash. Planned as so worded (tickets 307 and 316; until then the times are a group with the time zone and the Repeat Rule, and clash with every other group shown).
_Avoid_: Part (on its own), field set, section

**Divergence**:
One Event changed along two lines since a common Base, from which FreeCal makes one state: an Incoming Sync's comparison (with the read-back of FreeCal's own write), an Undo, a redo or a Revert Change over changes made since, or a Stale Edit. The sides are the Base, Ours and Theirs; it ends combined or in a Clash. An action over several Calendars or UIDs is one Divergence per Calendar and UID.
_Avoid_: Generalized conflict, conflict (a Conflict is a Clash left open), three-way merge

**Clash**:
Where a Divergence can't combine: both lines changed the same Field Group differently, deleted against changed (the whole Event or one Occurrence), or a Repeat Rule Clash. A Clash anywhere in an Event combines nothing of it. A Clash that an Incoming Sync leaves open is a Conflict.
_Avoid_: Conflict (the one left open), collision

**User-Triggered Divergence**:
A Divergence that appears while the core handles an action of the user, so that the window can ask before anything is written: an Undo, a redo, a Revert Change, a Stale Edit.
_Avoid_: Interactive conflict, local divergence

**Sync Divergence**:
A Divergence that appears without an action of the user: an Incoming Sync's, the read-back's included. A Clash in it becomes a Conflict.
_Avoid_: Sync conflict, remote divergence

**Two-Way Comparison**:
Comparing two states without a Base, by choosing a side for each part where they differ: the import compared with its Calendar (no Divergence: the user always chooses), an Event created on both sides, a Stale Edit whose read Snapshot is gone, a Conflict with no Last Agreed Version.
_Avoid_: Two-way merge, diff

**Repeat Rule Clash**:
The Clash where one side changed what makes an Event's Occurrences (its Repeat Rule, its start, its time zone, all-day or timed, repeating at all) and the other changed that too, or any Exception or Excluded Date: the Occurrences and their Exceptions are then chosen whole, from one side.
_Avoid_: Shape Clash, rule conflict

**Field Group Comparison**:
The one dialog for a Divergence of one Event, and for an import compared with its Calendar: a row per part where the two sides differ, each chosen from one side, preset to the side the combination takes, Clashes to Theirs and marked, with "All …" for each side; only Save writes. Its title reads "Compare '<title>'".
_Avoid_: Undo Prompt, conflict dialog, merge dialog, Clash dialog

**Event Comparison List**:
The dialog for a Divergence over several Events: a line per Event that differs, chosen Theirs, Ours or "select", which opens that Event's Field Group Comparison; its Save writes them all as one Snapshot. Its title reads "Compare 3 Events".
_Avoid_: Conflict list (the window's list of open Conflicts), Clash list

**Current-Version Mark**:
One of two marks saying which Entry Version is the current version of its Event on that side. The user's is the Event's open Version Span; the server's, on the Event's row (`server_version`), is FreeCal's record of what the server holds. An Entry Version that both sides agree on is named by both.
_Avoid_: Mark (on its own: a Status Mark is a badge, an Unsent Mark an hourglass), current flag, head

**Snapshot Writer**:
The handle through which one Database Transaction makes one Snapshot: Entry Versions are written and their Version Spans opened and ended through it, and the Snapshot is written with its first change, never for a step that changes nothing. Only the Calendar History's module writes Entry Versions and Snapshots, through it.
_Avoid_: History writer, version store

**Snapshot ID**:
A Snapshot named by its place in the line: the line's order is the order of the Snapshots' IDs, and an ID is never given out again. The **newest Snapshot made** is the highest ID given out, its Snapshot kept or dropped since; a read names it.
_Avoid_: Snapshot number, revision

**History Horizon**:
The newest Snapshot the 90-day drop has taken. A read made at an older Snapshot can't be told any more, and is refused as unknown (a Two-Way Comparison from ticket 311); one at the History Horizon or newer can, even where its own Snapshot is gone.
_Avoid_: Oldest kept Snapshot (a removed Calendar can take one too), cutoff

**Event Times**:
An Event's start and end as the Event holds them: an all-day Event's dates, or a timed Event's wall times, each with its own Event Time Zone (ADR 0007). Ends are exclusive. An import reads them from the file, and the Local Store's reader parses them once from their Event Times Text.
_Avoid_: When, stored when, imported when

**Shown Times**:
An Event's times as the window shows them and sends them back: wall times in the Display Time Zone, without zones, or an all-day Event's dates. Computed from the Event Times; an edit turns them back into Event Times, keeping the Event Time Zones.
_Avoid_: When, display times

**Event Times Text**:
The text of an Event's Event Times in their five Local Store columns (all-day, start, end, start zone, end zone), as the Local Store's reader reads them and the writers write them.
_Avoid_: When Columns

**Repeat Rule**:
A Recurring Event's rule text with the rule built from it at its Event Times, which gives its Occurrences.

**Event Schedule**:
An Event's Event Times with, for a Recurring Event, its Repeat Rule built at them and its Excluded Dates. They change only together, so a rule is never one built at other times than its Event's, and an Event that doesn't repeat has no Excluded Dates.
_Avoid_: Schedule (on its own: the Sync Scheduler decides when FreeCal syncs)

**Derived UTC instants**:
The start and end of an Event Entry's current Entry Version as UTC instants, computed from its wall times and Event Time Zones with the build's time zone rules and kept beside it while it is current. They are no part of what the Entry Version holds, so no Snapshot records them; making a version current computes them, and opening the Local Store under other time zone rules recomputes them in place.
_Avoid_: UTC times (on their own), cached times

**Store Check**:
The function that asks a Local Store whether its stored invariants hold, each as a named query, and reports every violation. The tests run it, and debug builds after every write to the Calendar History; it is where those invariants are recorded.
_Avoid_: Integrity check (SQLite's own, of the file), validation, fsck

**Server Object**:
What a server stores as one piece and FreeCal writes back: one CalDAV resource at its href, or one Google event resource. It can hold several Entry Versions.
_Avoid_: Resource (on its own), remote event, original server data

**CalDAV Server Object**:
A Server Object of a CalDAV Calendar: one resource, holding the components of exactly one UID, kept as the Entry Versions read from it, with no text; the CalDAV table holds where it is, its ETag and a mark if FreeCal couldn't read everything of it (ADR 0017). It is the Server Object of its Calendar and UID, whichever href holds it, so a move to another href doesn't make it another one.
_Avoid_: Calendar object resource, CalDAV event

**Google Server Object**:
A Server Object of a Google Calendar: one Google event resource, a single Event, a Recurring Event or one Exception, kept as the JSON received. Until the code follows ADR 0017; then it is kept as the Entry Versions read from it, with no JSON.
_Avoid_: Google event (on its own)

**CalDAV table**:
The table of the CalDAV resources the Sync Engine keeps, one row per CalDAV Server Object: its Calendar, UID, href, ETag and a mark if FreeCal couldn't read everything of it (ADR 0017). It holds no text and no Event content.
_Avoid_: Mirror, resource table

**iCal calendar level**:
What an iCalendar text holds outside its Events, directly in its `VCALENDAR`, such as the calendar's name or the definitions of time zones. FreeCal keeps nothing of it but the definition of a time zone it doesn't know. "Calendar level" for short where the sentence is about such a text.
_Avoid_: Calendar properties, header

**Ignored Resource**:
A CalDAV resource the Sync Engine fetched but doesn't keep in the CalDAV table, such as one holding several UIDs, one without Events (only tasks) or one it couldn't read. It is remembered with its ETag, so that only a Full Fetch fetches it again before it changes; one it couldn't read is remembered without, so that it is fetched on every Incoming Sync until it reads. It has no Events and no Entry Versions.
_Avoid_: Skipped object, rejected resource

**Forget an Ignored Resource**:
Remove an Ignored Resource from the Sync Engine's memory, as an Incoming Sync finds it gone from the server or kept in the CalDAV table now.
_Avoid_: Unignore, release

**Ambiguous UID**:
A UID that more than one CalDAV resource of a Calendar holds, which RFC 4791 §4.1 forbids. One of them keeps the UID: it is kept in the CalDAV table, as the UID's Corresponding Server Object, and the others are Ignored Resources. The first by a fixed order keeps it among new ones; once kept, it keeps it for as long as it holds it, and when it stops, an Ignored Resource holding the UID takes over (ADR 0015). A resource holding several UIDs makes none of them ambiguous, as it is ignored for that.
_Avoid_: Duplicate UID, shared UID

**Incoming Sync Plan**:
What one Incoming Sync will write for the UIDs it fetched, decided before anything is written: which of the server's versions become current, which of the user's versions they replace, and where the server's marks go.
_Avoid_: Sync plan (on its own), diff

**Incoming Sync Writer**:
The part of the Calendar History that writes an Incoming Sync Plan: the Entry Versions taken in and the server's marks, as one Incoming Sync Snapshot, or the marks alone where no Event changes.
_Avoid_: Importer, Snapshot Writer (which makes any Snapshot)

**Known Server Resources**:
The resources the CalDAV table keeps and the Ignored Resources of a Calendar, by address, with their ETags: what an Incoming Sync compares the server's listing with, so that it fetches only what changed, unless it is a Full Fetch, and finds what went.
_Avoid_: Known set, known objects

**Combined Event Key**:
A Calendar, a UID and a recurrence ID, equal when all three are. The core and the window name Events by their Event Entry's ID and Occurrences by their Occurrence Identity, and the Snapshot Writer adds an Event that isn't an Exception to the Event Entry of its Calendar and UID, an Exception to a new one. It is no identity: an Exception's recurrence ID can change its form, and a deleted Exception and a new one can share it. An Unsent Change is about the Event Entry, by its ID.
_Avoid_: Key (on its own), Event Key (on its own), Event Key in Calendar, Event ID (that is the Event Entry's ID)

**Recurrence ID**:
Names the Occurrence an Exception changes, by its original start: a date for an all-day Event, otherwise a time in the Event Time Zone of its Recurring Event. Without the Recurring Event, a time with a zone is in UTC, and a date or a floating time stays as it came. Two are the same Occurrence when their texts are equal (ADR 0022). It only maps an Exception to its Occurrence; what identifies the Exception is its Event Entry's ID.
_Avoid_: Recurrence ID as obtained, recurrence ID as given, raw recurrence ID, normalised recurrence ID

**Re-form**:
To put an Exception's recurrence ID into another form because its Recurring Event's start changes zone or kind, such as from a time to a date (ADR 0022). It makes a new Entry Version of the same Event Entry. The code says conform.

**Original start**:
The start an Occurrence has by its Recurring Event's Repeat Rule, before any change moves it; what its recurrence ID names.

**Excluded Date**:
The original start of a cancelled Occurrence, held in its Recurring Event's Event Schedule: a date for an all-day Event, otherwise a wall time in its Event Time Zone (ADR 0022). iCalendar writes them as `EXDATE`.
_Avoid_: EXDATE (outside iCalendar), exclusion, cancelled date, Normal Form

**Corresponding Server Object**:
The one Server Object of a Calendar that a UID's Entry Versions belong to. On CalDAV, the one CalDAV Server Object holding that UID, as any other resource holding it is an Ignored Resource; on Google, the Google Server Object holding that UID and Occurrence.
_Avoid_: Owner, primary object, home object

**Database Transaction**:
One SQLite transaction on the Local Store, committed all or nothing. Every write takes one; a Snapshot is made inside one, and so are an Incoming Sync's writes of the Server Objects.
_Avoid_: Transaction (on its own), db transaction

**Write Permission**:
A value that only one module can make and that every write to the tables it guards takes, so the compiler keeps other code from writing them. The Calendar History's covers Events, Entry Versions, Snapshots, Conflicts, removing why a send failed, and deleting Calendars and accounts; the Sync Engine's covers the Server Objects, the Ignored Resources and keeping why a send failed. Goes when the code follows ADR 0023.
_Avoid_: Token, Journaled, owner

**Guard**:
The module that alone writes a set of tables, by holding their Write Permission: the Calendar History or the Sync Engine. Not the Mass-Change Guard, which is user-facing. Goes when the code follows ADR 0023.
_Avoid_: Owner, gatekeeper

**Unguarded Write**:
A write to the Local Store that no Guard's Write Permission covers, such as to accounts, Calendars, settings, the sidebar, the view or the time zone rules. It still runs in a Database Transaction. Goes when the code follows ADR 0023.
_Avoid_: Free write, open write

**Sync Engine**:
The code that exchanges a Calendar's changes with its server, by Incoming Syncs and Outgoing Syncs. It is the only code that writes the Server Objects and the Ignored Resources.
_Avoid_: Syncer, sync module, server code

**Sync activity**:
One sync of a Calendar with its server. A Calendar has at most one at a time; a sync asked for meanwhile waits for it.
_Avoid_: Sync lock, running sync

**Incoming Sync**:
The Sync Engine bringing in what the server changed in one Calendar: it compares what it fetched with the user's current versions and those with the server's mark, and writes what follows as one Incoming Sync Snapshot, or none where no Event changes. A First Sync is a Calendar's first Incoming Sync. "Sync" on its own means both directions, as the user sees it.
_Avoid_: Sync (on its own, for this direction), pull, fetch

**Outgoing Sync**:
The Sync Engine sending a Calendar's Unsent Changes, as they are when it begins, through its Sender. Before its requests it records what it is about to send as Unconfirmed Sent Changes. Once the requests are done, one Database Transaction records what the server took: the Server Objects' new ETags, and the server's Current-Version Marks on the Entry Versions sent. It makes no Snapshot, but for an Incoming Sync Snapshot where the server stored another form of an Event than it was sent, or someone else has changed it since.
_Avoid_: Send (on its own), push, upload

**Read-back**:
The fetch of what the server took without giving an ETag, after an Outgoing Sync's requests and before its closing Database Transaction.
_Avoid_: Re-fetch, verification

**Closing Database Transaction**:
The one Database Transaction that records what became of an Outgoing Sync after its requests.
_Avoid_: Final commit

**Unconfirmed Sent Change**:
The record, for one Calendar and UID, of the Entry Versions an Outgoing Sync sends, unchanged Exceptions sent along included, and of the Event Entries it deletes on the server. It is made before the requests and goes once FreeCal knows whether the server took them; where an answer was lost or doesn't tell, or FreeCal stopped, it stays until the next Incoming Sync of the Calendar that succeeds. If the server then holds what was sent, that Incoming Sync compares with the versions sent instead of those with the server's mark, so the user's own sent version isn't taken for a change on the server (ADR 0019). Table `unconfirmed_sent_change`, normally empty.
_Avoid_: Unanswered Send, pending send, outbox entry

**Sender**:
The code that sends the Unsent Changes, deciding between create, update and delete by whether the UID they are about has Events and a Corresponding Server Object. On CalDAV it sends per Calendar and UID, one resource for all its Unsent Changes, whatever their recurrence IDs, built from the user's Entry Versions alone.
_Avoid_: Uploader, pusher, outbox

**Sync Scheduler**:
The code that decides when FreeCal syncs: Polls, syncs on window focus, on waking from sleep, after local edits and when Calendars are added, sync now, and the system's network status. It only decides; the syncs run one Account after another on one thread.
_Avoid_: Sync timer, sync loop, syncer

**Poll**:
The regular sync of every server Account, every 5 minutes while the window is open and every 15 minutes in the background. Any sync of every Account restarts its period.
_Avoid_: Refresh, periodic sync, tick

**Sync Outcome**:
How a finished sync ended: Synced, Offline, Paused or Sync Error.
_Avoid_: Sync result, Sync Status (it can also be Syncing)

**Running Sync**:
One sync of a server Account or Calendar while it runs, from its start, which shows Syncing, to its end, which gives its Sync Status how it ended. Ending it is the only way a sync changes a Sync Status; one dropped without an end leaves the Sync Status as before the sync.
_Avoid_: Sync job, sync handle, active sync

**First Sync**:
A Calendar's first Incoming Sync, a Full Fetch with no server's marks yet, after the Calendar was stored empty when the user added it.
_Avoid_: Baseline (that word is the squashed schema migration, ADR 0008), initial import

**Pinned Zone**:
The Event Time Zone FreeCal gave an Event that arrived with floating times (ADR 0007). It stays until the user changes the Event's time or moves it to another Calendar.
_Avoid_: Assumed zone, default zone

**Window Model**:
The frontend module that holds what the window shows (the Accounts and Calendars, the Sync Statuses, the Occurrences in view, the details of the Occurrence or Event open, today and the view) and keeps it current by re-reading on Signals. It only reads; changes go through the core and come back as Signals, except the window's own view, sidebar and settings.
_Avoid_: Store (on its own: the Local Store), app state, view model

**Window Dialogs**:
The frontend module that holds what is open over the calendar grid, one at a time, and the steps between them: an Event's details and editor, the recurrence scope question, the Field Group Comparison and the Event Comparison List, import, sending what a paused Calendar holds back, notices, settings and About, with the message at the bottom of the window.
_Avoid_: Modal manager, dialog stack, overlays

**Scope Prompt**:
The open question which Occurrences of a Recurring Event a change applies to (this one, this and following, or all of them), with the counts of the Exceptions it would change once read. Window Dialogs holds it; the Scope Dialog shows it.
_Avoid_: Scope question, recurrence dialog

**Occurrence Kind**:
What the core says an Event or an Occurrence is, in its Occurrence Reference, which decides whether a change to it asks the Scope Prompt: single, Occurrence of the rule, or Exception, one that changes an Occurrence of its Recurring Event. A **single-kind Exception** is an Exception that changes alone: an Event of its own, or one that names no Occurrence of its rule and still belongs to its Recurring Event (ADR 0022).
_Avoid_: Event type, recurrence kind, is-exception

**Occurrence Identity**:
How the core identifies an Occurrence at one Snapshot: the ID of an Event Entry, with a recurrence ID only for an Occurrence no Exception changed. The Event Entry is the Exception's for an Occurrence an Exception changed, the Recurring Event's for any other Occurrence of its rule, and the Event's own for a single Event. Without a recurrence ID it names an Event Entry that is itself one Occurrence, a single Event or an Exception; a Recurring Event's ID alone names none of its Occurrences. An Exception's has no recurrence ID, as that can change its form and the Exception's ID already identifies it. It holds no Occurrence Kind and no version. A recurrence ID that names no Occurrence any more names one that is gone. It means something only at a Snapshot, so the window holds it only inside an Occurrence Reference, and another Snapshot finds its Occurrence by Following an Occurrence (ADR 0025; planned, tickets 322 and 323).
_Avoid_: Occurrence Name, Occurrence ID, occurrence key

**Occurrence of the rule**:
An Occurrence that no Exception changed, as its Recurring Event's Repeat Rule gives it, with the Recurring Event's fields and its own times. Its Occurrence Identity is the Recurring Event's ID with its recurrence ID.
_Avoid_: Plain occurrence, unchanged occurrence

**Occurrence Reference**:
An Occurrence Identity with the Snapshot it was read at and its Occurrence Kind. Every Occurrence and every Occurrence's details carry one, the core copying the Snapshot from the read's Database Transaction, so all the references one read answers name the same Snapshot. Every change to an Occurrence, and every count before one, hands it back; the core judges it at its Snapshot, kind included, and stops as for a bug at one no read gave: one whose identity names no Occurrence of that kind then, or of a kind the change doesn't take (ADR 0021, "A call the window never makes"). It treats one whose Snapshot is no longer current for the Event as a Stale Edit, and refuses one at a Snapshot it can't tell the Event at: older than the History Horizon, or newer than the newest made. The window holds it opaque, as the only way it names an Occurrence: it reads only the kind, and compares two only whole and only from one answer of the core (ADR 0025; planned, ticket 323). An Event's History it names by the Event Entry's ID.
_Avoid_: Occurrence handle, read token, Occurrence Version

**Following an Occurrence**:
Finding, at another Snapshot, the Occurrence an Occurrence Reference named at its own, or the reason it is gone: by its original start in that Snapshot's form, an Exception by its Event Entry's ID, a single Event and the first Occurrence of the Recurring Event it became by their start; never by a shift or a number in the series (ADR 0025). One function of the core does it, for the check before a change, the refresh of open details, the references the window holds at each read of the grid, and a change saved over a later one. It lets no change through: a Stale Edit is still decided by the Occurrence's parts. Planned as so worded (tickets 322 and 323).
_Avoid_: translating, re-keying, mapping an Occurrence

**Stale Edit**:
A change of the user's (an edit, a move, a resize, a delete, a Save in the Field Group Comparison) made on a read whose Snapshot is no longer current for that Event: the Entry Versions the change would write differ between that Snapshot and now. Those are the Occurrence's two parts, the Event Entry without a recurrence ID in its Calendar and UID (the single Event or the Recurring Event) and the Exception at its recurrence ID, each or none; an Event of the kind single, changed alone, is its own Event Entry alone. A change in "this and following" or "all events", which writes Exceptions the Occurrence Reference doesn't cover, hands back the Scope Prompt's Snapshot too, which the counts carry, and is stale where any Event Entry of its Calendar and UID differs between that Snapshot and now. An Undo that brings back what was read makes the read current again. A Stale Edit is a User-Triggered Divergence, with what was read as the Base, the change as Ours and the current state as Theirs. Without a Clash the two are combined and saved, with a toast; with one nothing is saved and the Field Group Comparison asks, Cancel going back to the draft. It is never a Conflict: the user is there when it happens and is asked at once (ADR 0019). Planned as so worded (tickets 311, 306, 291 and 301; tickets 300 and 302 built the first form).
_Avoid_: Stale write, edit conflict

**Window Shown**:
Whether the window has been shown since FreeCal started. Once it has, the shell no longer shows the window by itself when the frontend is slow to start, since the user may have closed it to the tray.
_Avoid_: Shown once, first show

**Forward Undo Step**:
An Undo Step that Ctrl+Z may take back: a change of the user's own, an import, a restore or a redo.
_Avoid_: Forward step

**Back Undo Step**:
An Undo as an Undo Step, which a redo may take back.
_Avoid_: Back step, backward step

**App ID**:
The reverse-domain name the desktop knows an app by. FreeCal and FreeCal Dev each have their own.
_Avoid_: Bundle identifier, package name

**Packaged configuration**:
The second configuration file, `src-tauri/tauri.packaged.conf.json`, that makes a build FreeCal instead of FreeCal Dev.
_Avoid_: Release configuration, production configuration
