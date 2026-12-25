// Generated from the Rust core by core/src/typescript.rs. Don't edit;
// run `FREECAL_WRITE_TYPES=1 cargo test -p freecal-core` instead.

export type Account = { id: AccountId, provider: Provider,
/**
 * Where a server Account syncs and who it logs in as; none for the
 * Local Account.
 */
server: ServerLogin | null, };

/**
 * Branded in TypeScript, so that it can't be mixed up with other IDs.
 */
export type AccountId = number & { readonly __brand: "AccountId" };

export type AccountSyncStatus = { accountId: AccountId, report: SyncStatusReport, };

/**
 * A server Account just added, with the Calendars its server offers.
 */
export type AddedAccount = { account: Account, available: Array<AvailableCalendar>, };

/**
 * Why a single-kind Exception changes alone, which its details say.
 */
export type Apart = "ofItsOwn" | "namesNoOccurrence";

/**
 * Whether the window is light or dark.
 */
export type Appearance = "system" | "light" | "dark";

/**
 * An Undo that would leave out Events, asking first: the Snapshot it
 * would take back, named as [`Undone`] names it, the UID it is limited
 * to, the Events it would leave out with why, and how many it would take
 * back ("Undo the others"). Its
 * answer is a call of [`crate::Core::undo_snapshot`] with the same
 * Snapshot and UID and an [`UndoAnswer`].
 */
export type AsksFirst = { takenBack: SnapshotId, namedChange: NamedChange, title: string | null, uid: string | null, leftOut: Array<LeftOut>, others: number, };

/**
 * A Calendar a server Account offers that the user hasn't added. FreeCal
 * stores nothing for it; it is fetched from the server each time.
 */
export type AvailableCalendar = {
/**
 * Where it lives on the server, which also names it to the core.
 */
url: string,
/**
 * Its name on the server, untrusted like every name; the last part of
 * its address when the server gives none.
 */
name: string,
/**
 * Its colour on the server, if it has a usable one.
 */
colour: Colour | null,
/**
 * Whether the server doesn't allow the user to change it, so that it
 * becomes a Read-only Calendar.
 */
readOnly: boolean, };

export type Calendar = { id: CalendarId, accountId: AccountId, name: string, colour: Colour,
/**
 * Whether the user shows this Calendar's Events or has hidden them.
 */
shown: boolean,
/**
 * A Read-only Calendar: the user can't change its Events now. It is one
 * when its server doesn't allow changing it or the user marked it
 * read-only; until 1.0, every newly added server Calendar starts
 * marked. The user's mark only stops new changes: Unsent Changes made
 * before it are still sent.
 */
readOnly: boolean,
/**
 * Whether its server doesn't allow the user to change it, so that it
 * stays read-only whatever the user marks.
 */
serverReadOnly: boolean, };

/**
 * Branded in TypeScript, so that it can't be mixed up with other IDs.
 */
export type CalendarId = number & { readonly __brand: "CalendarId" };

export type CalendarSyncStatus = { calendarId: CalendarId, report: SyncStatusReport,
/**
 * Whether its First Sync is unfinished, whatever its Sync Status: its
 * Events may be missing. The Local Store says so, not the running
 * syncs, so that it holds after a relaunch too.
 */
firstSyncUnfinished: boolean, };

/**
 * (new term) How many Events, UIDs in the Calendar `calendar`, an Undo
 * changed there.
 */
export type ChangedIn = { calendar: CalendarId, events: number, };

/**
 * A Calendar's colour, always `#rrggbb` in lower case, so that it can only
 * ever be a colour wherever it is used.
 */
export type Colour = string;

/**
 * A failure as it crosses the application interface: a code the frontend
 * translates through its i18n layer, with the names of files it is about.
 * Most codes stand for a [`CoreError`]; the last ones are failures of the
 * shell's own commands.
 */
export type ErrorCode = { "code": "localStoreFailed" } | { "code": "dataDirectoryFailed" } | { "code": "localStoreInUse" } | { "code": "accountNotFound" } | { "code": "calendarNotFound" } | { "code": "calendarReadOnly" } | { "code": "eventHasGuests" } | { "code": "eventNotFound" } | { "code": "changedSinceRead", meanwhile: Meanwhile, } | { "code": "endBeforeStart" } | { "code": "invalidRepeat" } | { "code": "occurrenceNotFound" } | { "code": "dayOnlyFromFirst" } | { "code": "unreadableServerObject" } | { "code": "emptyCalendarName" } | { "code": "invalidColour" } | { "code": "localAccountCannotBeRemoved" } | { "code": "newerLocalStore" } | { "code": "invalidSidebarWidth" } | { "code": "importUnreadable", file: string, } | { "code": "importNotCalendar", file: string, } | { "code": "importZipWithoutCalendars", file: string, } | { "code": "importTooLarge", file: string, } | { "code": "snapshotNotFound" } | { "code": "snapshotTakenBack" } | { "code": "undoChangesNothing" } | { "code": "undoUidNotChanged" } | { "code": "notLocalAccount" } | { "code": "notLocalCalendar" } | { "code": "notServerCalendar" } | { "code": "calendarNotAvailable" } | { "code": "invalidServerUrl" } | { "code": "wrongCredentials" } | { "code": "serverUnreachable" } | { "code": "secureConnectionFailed" } | { "code": "notCalDavServer" } | { "code": "serverRefused", status: number, message: string, } | { "code": "writesRefused" } | { "code": "keyringUnavailable" } | { "code": "passwordNotInKeyring" } | { "code": "redirectedElsewhere", url: string, } | { "code": "noFileToImport" } | { "code": "linkNotAllowed" } | { "code": "linkNotOpened" } | { "code": "windowNotShown" } | { "code": "startAtLoginRefused" } | { "code": "startAtLoginFailed" };

/**
 * What the user gives an Event when creating or editing it.
 */
export type EventDraft = { calendarId: CalendarId, title: string, shownTimes: ShownTimes, location: string,
/**
 * The plain-text description. When it equals the plain-text form of an
 * Event's description, the original is kept byte for byte.
 */
description: string,
/**
 * The repeat rule, none for an Event that doesn't repeat. When it
 * equals an Event's `repeat`, its stored rule is kept as it is.
 */
repeat: Repeat | null, };

/**
 * The ID of an Event Entry, a row of `event_entry`: it stays for its whole
 * life, through edits and its recurrence ID changing form, and is never given
 * out again, by `AUTOINCREMENT` (ADR 0023, "Event Entries, Entry Versions
 * and Version Spans").
 * The core interface and the window name an Event by it, as the core reads
 * its "made by", Server Object and History by it, and its details by the
 * Occurrence Identity that holds it; the window gets
 * it as a number, branded in TypeScript, and hands it back, and one that
 * names no current Event is [`crate::CoreError::EventNotFound`], but for
 * its History, and for a change to an Event Entry whose Event was deleted,
 * which is refused as deleted meanwhile ([`crate::Meanwhile::Deleted`]).
 */
export type EventEntryId = number & { readonly __brand: "EventEntryId" };

/**
 * An Event Fingerprint: a hash of the current Entry Version IDs of all of
 * an Event's Event Entries in its Calendar and UID, the Recurring Event's
 * and every Exception's, from one read. A change that writes Event Entries
 * its [`crate::OccurrenceReference`] doesn't cover, in a wider scope or to
 * a Recurring Event opened whole, hands it back, and is refused
 * ([`crate::CoreError::ChangedSinceRead`]) when the current one differs;
 * an Undo that brings back the Entry Versions read makes it equal again.
 * A 64-bit SipHash (Rust's `DefaultHasher`), as hex: two sets of Entry
 * Versions give one by chance about once in 2^64 comparisons. Rust doesn't
 * promise the same hash across its versions, so a fingerprint compares
 * equal only within one run of the app, and nothing stores one.
 * Plain on the wire and opaque to the window, which hands it back as it
 * got it; its field is private to the Local Store, so the rest of the core
 * only compares it.
 */
export type EventFingerprint = string & { readonly __brand: "EventFingerprint" };

/**
 * What the Snapshot of an [`EventHistoryLine`] did to the Event.
 */
export type EventHistoryChange = { "kind": "appeared", title: string, } | { "kind": "changed", changes: Array<FieldGroupChange>, } | { "kind": "deleted" };

/**
 * One line of an Event's History: a Snapshot that changed the Event.
 */
export type EventHistoryLine = {
/**
 * When the Snapshot was made, in RFC 3339 UTC.
 */
madeAt: string, origin: SnapshotOrigin,
/**
 * Whether it is a line of the Recurring Event in the History of one
 * of its Exceptions, from before the Exception existed.
 */
ofRecurringEvent: boolean, change: EventHistoryChange, };

/**
 * What kind of Event an Event or an Occurrence is, which says whether a
 * change to it asks the Scope Prompt.
 */
export type EventKind = "single" | "recurringEvent" | "exception";

/**
 * The Exceptions that a change to an Occurrence reaches in each scope,
 * besides the one changed (see [`ScopeExceptions`]), the fields in which
 * the Recurring Event changes, and those of them it takes from the changed
 * Occurrence beyond the edit, and the Event Fingerprint of the read they
 * were counted in, which the user's choice hands back.
 */
export type ExceptionCounts = { thisAndFollowing: ScopeExceptions,
/**
 * None when "all events" isn't offered: the change moves the
 * Occurrence to another day, and it isn't the first
 * ([`CoreError::DayOnlyFromFirst`]).
 */
all: ScopeExceptions | null,
/**
 * The fields in which the Recurring Event changes, which those that
 * stay take when the user asks for it, and "Also change …" names.
 */
taken: TakenFields,
/**
 * Of those, the ones the edit left as they were: values of its own of
 * the changed Occurrence, an Exception, that the Recurring Event takes
 * beyond the edit, which the question names in a line (ticket 262).
 */
ownValues: TakenFields, fingerprint: EventFingerprint, };

/**
 * What an import does with the Events its Calendar already has (same UID),
 * chosen once per import.
 */
export type ExistingEvents = "update" | "skip" | "copy";

/**
 * The Field Groups (`GLOSSARY.md`), as the window is told which changed
 * meanwhile ([`crate::Meanwhile`], [`crate::SavedEdit`]).
 */
export type FieldGroup = "times" | "title" | "location" | "description" | "unimplemented";

/**
 * A Field Group (`GLOSSARY.md`) in which a version differs from the one
 * before, with the old and the new value as the details show them. Titles,
 * Locations and descriptions are stored fields, for the window to show as
 * text only.
 */
export type FieldGroupChange = { "group": "times", before: ScheduleShown, after: ScheduleShown, } | { "group": "title", before: string, after: string, } | { "group": "location", before: string, after: string, } | { "group": "description", before: string, after: string, } | { "group": "unshown", of: ShownGroup, };

/**
 * The last sync of an Account or Calendar that finished.
 */
export type FinishedSync = {
/**
 * When it finished: an instant, in RFC 3339 UTC, as the overall
 * status's last sync.
 */
at: string, outcome: SyncOutcome, };

export type Frequency = "daily" | "weekly" | "monthly" | "yearly";

/**
 * What running an import did.
 */
export type ImportOutcome = {
/**
 * How many Events it added, copies included.
 */
imported: number, updated: number, skipped: number,
/**
 * How many stored Exceptions it deleted, cancelled ones included,
 * whose Occurrence an updated Event's file has no Exception for
 * (tickets 255 and 284).
 */
removed: number,
/**
 * How many Exceptions went because another changes the same
 * Occurrence: from the file, those not written, and from the Calendar,
 * those deleted beside the one the file's replaces (ticket 284).
 */
leftOut: number, };

/**
 * An import preview as the window shows it: the counts, not the Events.
 */
export type ImportSummary = { calendarId: CalendarId, newEvents: number, existingEvents: number, pinned: Array<PinnedZone>, };

/**
 * The first Snapshot after the one taken back that changed the Occurrence
 * of the Event `event`, and its origin, which names what the user did for one of their
 * own; `replaced` where it put the server's version in place of the
 * user's (a Server Event Replacement, ADR 0019), which the dialog offers
 * to restore. None is recorded before ticket 190, which sets it.
 */
export type LaterChange = { event: EventEntryId, snapshot: SnapshotId, origin: SnapshotOrigin, replaced: boolean, };

/**
 * An Event an Undo leaves out, by the ID of the Event it is named by
 * ([`named_by`]), whose details the dialog opens, with its Calendar, its
 * UID, which an Undo limited to it takes ("Restore my version"), and that
 * Event's title, and why. For one side of a move, they are the side the
 * Undo takes back.
 */
export type LeftOut = { event: EventEntryId, calendar: CalendarId, uid: string, title: string, reason: LeftOutReason, };

/**
 * Why an Undo leaves out an Event.
 */
export type LeftOutReason = { "kind": "conflict", later_changes: Array<LaterChange>, } | { "kind": "readOnly" } | { "kind": "moveSide", other_side: Unwritable, then: MoveSideTakenBack, };

/**
 * What changed since a read, for a change refused as a Stale Edit
 * ([`CoreError::ChangedSinceRead`]).
 */
export type Meanwhile = { "kind": "changed", groups: Array<FieldGroup>, } | { "kind": "deleted" };

/**
 * What taking back the one side of a move that can be written does.
 */
export type MoveSideTakenBack = "restoredInOrigin" | "deletedFromTarget";

/**
 * The change an Undo's toast names, by its origin and when it
 * was made: the Snapshot taken back, or, where that is an Undo, the change
 * it brings back, so a redo's toast names it as the first Undo's toast
 * did: following the Undos down, the first Snapshot that isn't an Undo.
 * Where the line no longer holds that Snapshot, the Snapshot taken back.
 */
export type NamedChange = { origin: SnapshotOrigin,
/**
 * An instant, in RFC 3339 UTC.
 */
madeAt: string, };

/**
 * One dated appearance of an Event in the grid. A single Event has exactly
 * one; Recurring Events get one per date they fall on.
 */
export type Occurrence = {
/**
 * Its Occurrence Reference, from the same read: its identity, which its
 * details are read by, with its `event` the Event it belongs to, an
 * Exception's own; and the Event Kind of its Event, an Occurrence the
 * rule gives the Recurring Event's.
 */
reference: OccurrenceReference, calendarId: CalendarId, title: string, shownTimes: ShownTimes,
/**
 * Whether its Event has guests, which makes it read-only (spec:
 * "Attendees"), as [`OccurrenceDetails::has_guests`] says.
 */
hasGuests: boolean,
/**
 * Since when its Event has an Unsent Change, an instant in RFC 3339
 * UTC, for the dashed outline (spec: "Event chips stay sparse"); none
 * when it has none. It is its Event's [`OccurrenceDetails::unsent_change`]: an
 * Occurrence that an Exception changed has the Exception's, any other
 * Occurrence of a Recurring Event the Recurring Event's.
 */
unsentSince: string | null, };

/**
 * An Occurrence, or an Event opened whole, with everything its details and
 * editor show, read by its Occurrence Identity in one read
 * ([`Core::occurrence_details`](crate::Core::occurrence_details)): an
 * Occurrence of the rule has its own times with its Recurring Event's other
 * values and Event Kind, an Exception, a single Event and a Recurring Event
 * opened whole their own.
 */
export type OccurrenceDetails = {
/**
 * Its Occurrence Reference, from the same read. For an Occurrence an
 * Exception changed its identity is the Exception's, also when the
 * identity it was read by named it by its Recurring Event and
 * recurrence ID, as when the Exception was made since. Its Event Kind
 * says whether a change to it asks the Scope Prompt: an Occurrence of
 * the rule is the Recurring Event's.
 */
reference: OccurrenceReference,
/**
 * For an identity that names no recurrence ID (an Event opened whole,
 * or an Exception wherever it was opened), the Event Fingerprint of its
 * Event's Event Entries, from the same read, which the edit and the move
 * of an Event opened whole hand back: a Recurring Event's writes its
 * Exceptions too. None for an Occurrence of the rule, whose changes
 * hand back the counts' instead.
 */
fingerprint: EventFingerprint | null, calendarId: CalendarId, title: string,
/**
 * When it happens: an Occurrence of the rule's own times, else its
 * Event's.
 */
shownTimes: ShownTimes, location: StructuredText, description: StructuredText,
/**
 * The zone FreeCal gave the Event when it arrived with a time of day but
 * no time zone (ADR 0007), which its details mention.
 */
pinnedZone: string | null,
/**
 * A Recurring Event's repeat rule as the editor shows it, for an
 * Exception of the kind Exception its Recurring Event's; none for an
 * Event that doesn't repeat, a single-kind Exception too, and for a
 * rule the editor can't show, such as an hourly one.
 */
repeat: Repeat | null,
/**
 * Whether the repeat rule has more than `repeat` shows, such as the
 * weekdays of a weekly rule. Those are kept while the frequency stays.
 */
customRepeat: boolean,
/**
 * Whether the editor may change the repeat rule: a single Event's, a
 * Recurring Event's, and an Exception's, which is its Recurring
 * Event's; never a single-kind Exception's, as an Exception never
 * becomes another kind of Event Entry (ticket 277: the trigger
 * `event_entry_never_changes` keeps its `is_exception`).
 */
repeatEditable: boolean,
/**
 * Why it stands apart from its series, for a single-kind Exception,
 * which its details say; none for any other Event.
 */
apart: Apart | null,
/**
 * Whether it has guests, attendees other than the user, which makes
 * it read-only (spec: "Attendees"). For an Exception, whether its
 * Recurring Event has, as they are one Event on the server.
 */
hasGuests: boolean,
/**
 * Its Unsent Change, for "Not yet synced: …" with its reason (spec: "Event
 * details"); none when it has none.
 */
unsentChange: UnsentChange | null,
/**
 * The Snapshot that made it as it is now, the `begin` of its open
 * Version Span (ADR 0023); none where that Snapshot was dropped. A
 * shown History is read again when it changes.
 */
madeBy: SnapshotId | null, };

/**
 * An Occurrence Identity: how the core and the window identify an Occurrence,
 * which the window compares whole and reads the `event` of (held by review:
 * `src/lib/occurrenceIdentity.ts` is the one place the window turns an
 * identity into text, compares two or asks whether one opens an Event
 * whole). `event` is the Exception's ID for an Occurrence an Exception
 * changed, the Recurring Event's for any other Occurrence of its rule, and
 * the Event's own for a single Event or a Recurring Event opened whole; it
 * stays when an Exception's Event Kind changes, as when its Recurring Event
 * goes. A recurrence ID, in its one form
 * (ADR 0022) and compared with the stored ones as it is, only for an
 * Occurrence no Exception changed: an Exception's can change its form, and its
 * ID already identifies it. The Event Kind stands beside it, never in it.
 */
export type OccurrenceIdentity = { event: EventEntryId, recurrenceId?: RecurrenceId, };

/**
 * An Occurrence Reference: an Occurrence as it was read, which a change
 * to it hands back: its Occurrence Identity, the Occurrence Version it was
 * read at, and its Event Kind, which the window decides on the Scope
 * Prompt by. A change whose version is no longer current is a Stale Edit,
 * compared with the later change or refused
 * ([`CoreError::ChangedSinceRead`]); the core computes the kind again and
 * ignores the one handed back.
 */
export type OccurrenceReference = { identity: OccurrenceIdentity, version: OccurrenceVersion, kind: EventKind, };

/**
 * An Occurrence Version: the Entry Versions an Occurrence was read at, by
 * row ID, that of the Event Entry without a recurrence ID in its Calendar
 * and UID and that of the Exception at the Occurrence's recurrence ID,
 * each or none. A write handed one other than the current is refused
 * ([`crate::CoreError::ChangedSinceRead`]), but for a Stale Edit of an
 * Event as it is alone, which is compared with the Entry Versions it names
 * as the base (ticket 302); an Undo that brings back the
 * Entry Versions read makes it current again (ADR 0020). Plain on the wire
 * and opaque to the window, which hands it back as it got it; its fields
 * are private to the Local Store, so the rest of the core only compares it.
 */
export type OccurrenceVersion = { readonly __brand: "OccurrenceVersion" };

/**
 * The most important state of all server Accounts and Calendars, as the
 * status indicator and the tray show it (spec: "Overall status").
 */
export type OverallState = { "kind": "conflict" } | { "kind": "syncError" } | { "kind": "offline" } | { "kind": "syncing", byUser: boolean, } | { "kind": "synced" };

export type OverallStatus = { state: OverallState,
/**
 * The oldest of the server Accounts' and Calendars' last successful
 * syncs: all of them are synced at least up to then. None while one
 * of them hasn't synced since FreeCal started. An instant, in RFC 3339
 * UTC, not a wall time, so that the time since it doesn't jump across
 * a DST change.
 */
lastSync: string | null, };

/**
 * One piece of a paragraph.
 */
export type Piece = { "kind": "text", text: string, } | { "kind": "link", text: string, url: string, };

/**
 * How many Events of an import had floating times pinned to `zone`.
 */
export type PinnedZone = { zone: string, events: number, };

/**
 * A kind of calendar service FreeCal can talk to.
 */
export type Provider = "local" | "caldav";

/**
 * A recurrence ID in its one form (ADR 0022): with the Event of its UID
 * that isn't an Exception, a date beside an all-day start, otherwise the
 * wall time in that start's zone, with the zone; without it, a time with a
 * zone in UTC, and a date or a time without a zone as it came. Its text
 * follows from the original start it holds, so it is equal and ordered by
 * that text, as SQL compares the stored one; none, the Event that isn't an
 * Exception, comes first in an `Option`'s order. The form isn't in the
 * type: which one is right depends on another row, so the Store Check asks
 * it (ADR 0022, `store/check.rs`).
 *
 * The window gets it as its text, branded in TypeScript so that the window
 * can't make one; the core reads it back untrusted, as the Local Store's
 * ([`Self::read`]), and refuses one that doesn't read when it is
 * deserialized, as it refuses an [`crate::OccurrenceIdentity`] with one.
 */
export type RecurrenceId = string & { readonly __brand: "RecurrenceId" };

/**
 * A repeat rule as the editor sets it.
 */
export type Repeat = { frequency: Frequency,
/**
 * Every how many days, weeks, months or years; at least 1.
 */
interval: number, end: RepeatEnd, };

/**
 * When a Recurring Event stops.
 */
export type RepeatEnd = { "kind": "never" } | { "kind": "until", date: string, } | { "kind": "count", count: number, };

/**
 * What [`edit_event`] saved: the Event Entry of the Event afterwards, and
 * the Field Groups the later change touched that the change was combined
 * with, in the order of [`FieldGroup`]; none where nothing changed since
 * the read, or where the Event was created again.
 */
export type SavedEdit = { event: EventEntryId, combinedWith: Array<FieldGroup>, };

/**
 * An Event Schedule as an Event's History shows it.
 */
export type ScheduleShown = {
/**
 * In the Display Time Zone.
 */
shownTimes: ShownTimes,
/**
 * The repeat rule as the editor shows it, with `custom_repeat`, as
 * [`crate::OccurrenceDetails`] has them; none for an Exception.
 */
repeat: Repeat | null, customRepeat: boolean,
/**
 * The dates of the Excluded Dates, in the Event's wall time.
 */
excludedDates: Array<string>, };

/**
 * Which Occurrences of a Recurring Event a change to one of them changes.
 */
export type Scope = "this" | "thisAndFollowing" | "all";

/**
 * What the user chose in the Scope Prompt: the scope, and for "this and
 * following events" and "all events", which write Exceptions the window
 * never read, what becomes of them with the Event Fingerprint of the counts
 * the user chose by ([`WiderChoice`]). "This" carries none, by its type:
 * the Occurrence Reference covers what it writes, and a fingerprint would
 * refuse it over another Exception's change.
 */
export type ScopeChoice = { "scope": "this" } | { "scope": "thisAndFollowing" } & WiderChoice | { "scope": "all" } & WiderChoice;

/**
 * The Exceptions a change in one scope reaches. Those that `stay` keep
 * their own values of the [`TakenFields`] unless the user asks for them to
 * take the change too, and are counted only where that changes one
 * ([`Changes::differ_when_ticked`]). Those with values of their own, a
 * title, location, description or time that differs from what their
 * Recurring Event gives them, or naming no Occurrence of its rule (ADR
 * 0022), whose Occurrence the change drops, or that name none when it
 * changes the timing, are `dropped`, and the user removes them or keeps
 * them as single Events. The cancelled
 * Occurrences whose original start the changed rule doesn't give come
 * back, their excluded dates dropped; `cancelled_back` counts those the
 * user sees again (`Loaded::reshape`).
 */
export type ScopeExceptions = { stay: number, dropped: number, cancelledBack: number, };

/**
 * Why the Sender's last try to send the Unsent Changes of a UID didn't
 * send them (new term: Send Failure), kept with them until a send
 * succeeds, for "Not yet synced: …" with its reason (spec: "Event details"). It
 * covers only what is about the UID itself. What is about
 * its Account or Calendar is that one's Sync Status instead, and stores
 * none: the Account Offline, the Calendar's Sync Error (the server
 * refusing writes, a paused Calendar) or its First Sync unfinished. An
 * Unsent Change never tried has none either. The Local Store keeps it as
 * its JSON.
 */
export type SendFailure = { "kind": "serverChanged" } | { "kind": "addressTaken" } | { "kind": "waitingForServerVersion" } | { "kind": "unbuildable" } | { "kind": "failed", error: ErrorCode, };

/**
 * A server Account's server and the username it logs in with. Its
 * password lives in the keyring.
 */
export type ServerLogin = { url: string, username: string, };

/**
 * The settings of the Settings dialog, as the Local Store keeps them.
 */
export type Settings = { appearance: Appearance,
/**
 * Whether closing the window keeps FreeCal running in the background
 * where a system tray exists (US-103, US-106).
 */
runInBackground: boolean,
/**
 * Whether FreeCal starts at login (US-107). The shell turns it on or
 * off on the desktop before it is stored.
 */
startAtLogin: boolean, };

/**
 * A change to the settings: only the settings it gives change, so that
 * each change in the Settings dialog writes just that one setting.
 */
export type SettingsUpdate = { appearance?: Appearance, runInBackground?: boolean, startAtLogin?: boolean, };

/**
 * A Field Group whose changes an Event's History shows.
 */
export type ShownGroup = "times" | "title" | "location" | "description";

/**
 * An Event's times as the window shows them ([`EventTimes`]): wall-clock
 * times in the Display Time Zone, without zones. Ends are exclusive, so a
 * one-day all-day Event ends the next day.
 */
export type ShownTimes = { "kind": "allDay", start: string, end: string, } | { "kind": "timed", start: string, end: string, };

/**
 * The sidebar as the user left it: shown or hidden, and its width in `rem`,
 * or `None` for the default width. The frontend shows the width within its
 * limits without changing what is stored.
 */
export type SidebarState = { shown: boolean, width: number | null, };

/**
 * A message from the core saying that something changed.
 *
 * Always called Signals, never "events" (calendar Events) or "notifications"
 * (desktop notifications). Signals are fire-and-forget. The v1 Signals are
 * added by the tickets that first send them.
 */
export type Signal = { "kind": "calendarsChanged" } | { "kind": "occurrencesChanged", calendarIds: Array<CalendarId>, } | { "kind": "dateChanged", date: string, } | { "kind": "accountSyncStatusChanged" } & AccountSyncStatus | { "kind": "calendarSyncStatusChanged" } & CalendarSyncStatus;

/**
 * A Snapshot (ADR 0023, "Snapshots"), by its place in the line.
 */
export type SnapshotId = number & { readonly __brand: "SnapshotId" };

/**
 * Where a Snapshot's changes came from (ADR 0023, "Snapshots"), which
 * also decides where they may write. A Backup restore comes with
 * ticket 11, "Stop waiting and mark read-only" with ticket 200.
 */
export type SnapshotOrigin = { "kind": "userAction", action: UserAction, } | { "kind": "import" } | { "kind": "undo" } | { "kind": "firstSync" } | { "kind": "incomingSync" };

/**
 * What a change to stale Events does (ADR 0019, "A Stale Edit is no
 * Conflict"): refuse where the change clashes with the later one, or save
 * the user's change over it ("Save mine anyway").
 */
export type StaleChoice = "refuse" | "saveMine";

/**
 * An Event's description or location, ready to show and to edit.
 */
export type StructuredText = {
/**
 * One paragraph per line, for showing the text.
 */
paragraphs: Array<Array<Piece>>,
/**
 * The plain-text form, which the editor edits. A link whose text differs
 * from its URL is written as `text (url)`, so that the URL survives an
 * edit.
 */
text: string, };

/**
 * How a sync ended. The Local Store keeps it as its JSON.
 */
export type SyncOutcome = { "kind": "synced" } | { "kind": "offline" } | { "kind": "syncError", error: ErrorCode, };

/**
 * The Sync Status of one server Account or Calendar.
 */
export type SyncStatus = { "kind": "syncing", byUser: boolean, } | { "kind": "synced" } | { "kind": "offline" } | { "kind": "syncError", error: ErrorCode, };

/**
 * What "Sync status changed" says about one server Account or Calendar
 * (new term: Sync Status Report).
 */
export type SyncStatusReport = { status: SyncStatus,
/**
 * None until a sync of it has finished.
 */
lastSync: FinishedSync | null,
/**
 * Its Unsent Changes; an Account's are those of all its Calendars.
 */
unsentChanges: number, };

/**
 * The Sync Status of every server Account and Calendar, with the overall
 * status, as the window reads them on starting.
 */
export type SyncStatuses = { overall: OverallStatus, accounts: Array<AccountSyncStatus>, calendars: Array<CalendarSyncStatus>, };

/**
 * Which of an Event's title, location and description a change gives:
 * the fields a change of a Recurring Event gives its Exceptions when the
 * user asks for it ("Also change …"), never their start and end.
 */
export type TakenFields = { title: boolean, location: boolean, description: boolean, };

/**
 * (new term) The answer to an Undo that asks first (ADR 0020, "Asking
 * first"): "Undo the others", which takes back what it can and leaves out
 * the rest, or "… all over the later changes", which takes back, besides,
 * the Events in a Conflict, the state before the Snapshot winning by the
 * Field Groups in every Occurrence changed on both sides: each group it
 * changes is its, and the later changes to other groups stay. Neither
 * writes into a Calendar marked read-only or removed.
 */
export type UndoAnswer = "theOthers" | "allOverTheLaterChanges";

/**
 * (new term) What a call for an Undo, Ctrl+Z or redo gives back: the Undo
 * made, or, where it would leave out an Event, what it would leave out,
 * with nothing written (ADR 0020, "Asking first").
 */
export type UndoReply = { "kind": "undone" } & Undone | { "kind": "asksFirst" } & AsksFirst;

/**
 * What an Undo took back, for its toast: the Undo's own Snapshot, the
 * Snapshot it took back, the change its toast names ([`NamedChange`]),
 * the title of its Events where they share one ([`shared_title`]), and
 * how many Events the Undo changed in each Calendar, by Calendar.
 */
export type Undone = { undo: SnapshotId, takenBack: SnapshotId, namedChange: NamedChange, title: string | null, changed: Array<ChangedIn>, };

/**
 * The Unsent Change of an Event as the window gets it: since when it
 * waits, and why the Sender's last try to send it failed. A change made
 * after that try, or a Send Failure that can't be read, has none.
 */
export type UnsentChange = {
/**
 * An instant, in RFC 3339 UTC.
 */
since: string, sendFailure: SendFailure | null, };

/**
 * Why one side of a move can't be written.
 */
export type Unwritable = { "kind": "readOnly", calendar: CalendarId, } | { "kind": "removed" };

/**
 * The kind of a user action.
 */
export type UserAction = "created" | "edited" | "rescheduled" | "movedBetweenCalendars" | "deleted";

/**
 * The views the grid offers. FreeCal opens in month view on first launch,
 * then in the last-used one.
 */
export type View = "day" | "week" | "month";

/**
 * The choice of "this and following events" or "all events": the Event
 * Fingerprint of the [`ExceptionCounts`] it was made by, which the change
 * is refused by when the Event's Event Entries changed since
 * ([`CoreError::ChangedSinceRead`]), whether the Exceptions that stay take
 * the change of the [`TakenFields`] too, and whether those whose
 * Occurrence the change drops are removed, else kept as single Events.
 */
export type WiderChoice = { fingerprint: EventFingerprint, exceptionsToo: boolean, removeDropped: boolean, };
