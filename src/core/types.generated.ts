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
 * Whether the window is light or dark.
 */
export type Appearance = "system" | "light" | "dark";

/**
 * An Undo that would leave out Events, asking first: the Snapshot it
 * would take back, the UID it is limited to, the Events it would leave
 * out with why, and how many it would take back ("Undo the others"). Its
 * answer is a call of [`crate::Core::undo_snapshot`] with the same
 * Snapshot and UID and an [`UndoAnswer`].
 */
export type AsksFirst = { takenBack: SnapshotId, origin: TransactionOrigin, uid: string | null, leftOut: Array<LeftOut>, others: number, };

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
 * What a change to Events returns: its value, and the Journal Transaction
 * that undoes it, none when it changed nothing.
 */
export type Changed<T> = { journalTransaction: JournalTransactionId | null, value: T, };

/**
 * A Calendar's colour, always `#rrggbb` in lower case, so that it can only
 * ever be a colour wherever it is used.
 */
export type Colour = string;

/**
 * A Combined Event Key: a Calendar, a UID and a recurrence ID as the Event
 * Row holds it (ADR 0015), what an Unsent Change is about and how the core
 * interface names an Event (ADR 0018: its row ID changes with every edit).
 * The window gets it as one opaque string, branded in TypeScript, and only
 * compares it whole; the core reads it back untrusted, its UID being server
 * data, and finds its Event by comparing by Occurrence
 * ([`crate::event::Opened::load`]).
 */
export type CombinedEventKey = string & { readonly __brand: "CombinedEventKey" };

/**
 * Why an undo is a Dangerous Undo, which runs only once the user approved
 * it.
 */
export type DangerousUndo = {
/**
 * The later Journal Transactions it also undoes, oldest first.
 */
laterJournalTransactions: Array<LaterJournalTransaction>,
/**
 * How many of the Events it undoes have a change from a server among
 * the changes undone.
 */
serverChanges: number,
/**
 * Whether it changes more Events of a Calendar than the Mass-Change
 * Guard's thresholds allow.
 */
exceedsMassChangeGuard: boolean,
/**
 * How many Events it changes.
 */
events: number, };

/**
 * A failure as it crosses the application interface: a code the frontend
 * translates through its i18n layer, with the names of files it is about.
 * Most codes stand for a [`CoreError`]; the last ones are failures of the
 * shell's own commands.
 */
export type ErrorCode = { "code": "localStoreFailed" } | { "code": "dataDirectoryFailed" } | { "code": "localStoreInUse" } | { "code": "accountNotFound" } | { "code": "calendarNotFound" } | { "code": "calendarReadOnly" } | { "code": "eventHasGuests" } | { "code": "eventNotFound" } | { "code": "endBeforeStart" } | { "code": "invalidRepeat" } | { "code": "occurrenceNotFound" } | { "code": "unreadableServerObject" } | { "code": "emptyCalendarName" } | { "code": "invalidColour" } | { "code": "localAccountCannotBeRemoved" } | { "code": "newerLocalStore" } | { "code": "invalidSidebarWidth" } | { "code": "importUnreadable", file: string, } | { "code": "importNotCalendar", file: string, } | { "code": "importZipWithoutCalendars", file: string, } | { "code": "importTooLarge", file: string, } | { "code": "journalTransactionNotFound" } | { "code": "changedSinceJournalTransaction" } | { "code": "alreadyUndone" } | { "code": "undoneOnlyWhole" } | { "code": "snapshotNotFound" } | { "code": "snapshotTakenBack" } | { "code": "undoChangesNothing" } | { "code": "undoUidNotChanged" } | { "code": "notLocalAccount" } | { "code": "notLocalCalendar" } | { "code": "notServerCalendar" } | { "code": "calendarNotAvailable" } | { "code": "invalidServerUrl" } | { "code": "wrongCredentials" } | { "code": "serverUnreachable" } | { "code": "secureConnectionFailed" } | { "code": "notCalDavServer" } | { "code": "serverRefused", status: number, message: string, } | { "code": "writesRefused" } | { "code": "keyringUnavailable" } | { "code": "passwordNotInKeyring" } | { "code": "redirectedElsewhere", url: string, } | { "code": "noFileToImport" } | { "code": "linkNotAllowed" } | { "code": "linkNotOpened" } | { "code": "windowNotShown" } | { "code": "startAtLoginRefused" } | { "code": "startAtLoginFailed" };

/**
 * An Event with everything its details and editor show.
 */
export type Event = { combinedEventKey: CombinedEventKey, calendarId: CalendarId, title: string, shownTimes: ShownTimes, location: StructuredText, description: StructuredText,
/**
 * The zone FreeCal gave the Event when it arrived with a time of day but
 * no time zone (ADR 0007), which its details mention.
 */
pinnedZone: string | null,
/**
 * A Recurring Event's repeat rule as the editor shows it, for an
 * Exception its Recurring Event's; none for an Event that doesn't
 * repeat, and for a rule the editor can't show, such as an hourly one.
 */
repeat: Repeat | null,
/**
 * Whether the repeat rule has more than `repeat` shows, such as the
 * weekdays of a weekly rule. Those are kept while the frequency stays.
 */
customRepeat: boolean,
/**
 * For an Exception, the recurrence ID of the Occurrence of its Recurring
 * Event that it changed, in the Normal Form; none for every other Event.
 */
recurrenceId: string | null,
/**
 * Whether it has guests, attendees other than the user, which makes
 * it read-only (spec: "Attendees"). For an Exception, whether its
 * Recurring Event has, as they are one Event on the server.
 */
hasGuests: boolean,
/**
 * Its Unsent Change, for "Not yet synced: <reason>" (spec: "Event
 * details"); none when it has none.
 */
unsentChange: UnsentChange | null, };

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
 * How many Exceptions with values of their own a change to an Occurrence
 * in each scope reaches, besides the one changed: those whose title,
 * location, description or time differs from what their Recurring Event
 * gives them. They keep those values unless the user asks for them to take
 * the change too.
 */
export type ExceptionCounts = { thisAndFollowing: number, all: number, };

/**
 * What an import does with the Events its Calendar already has (same UID),
 * chosen once per import.
 */
export type ExistingEvents = "update" | "skip" | "copy";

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
 * What undoes it; none when it changed nothing.
 */
journalTransaction: JournalTransactionId | null,
/**
 * How many Events it added, copies included.
 */
imported: number, updated: number, skipped: number, };

/**
 * An import preview as the window shows it: the counts, not the Events.
 */
export type ImportSummary = { calendarId: CalendarId, newEvents: number, existingEvents: number, pinned: Array<PinnedZone>, };

/**
 * What a Journal Event Modification did to its Event.
 */
export type JournalEventModificationKind = "created" | "edited" | "deleted";

/**
 * A Journal Transaction: what undoes a change, or changes made together.
 */
export type JournalTransactionId = number & { readonly __brand: "JournalTransactionId" };

/**
 * The first Snapshot after the one taken back that changed the Occurrence
 * `key`, and its origin, which names what the user did for one of their
 * own.
 */
export type LaterChange = { key: CombinedEventKey, snapshot: SnapshotId, origin: TransactionOrigin, };

/**
 * A later Journal Transaction an undo also undoes, part or whole.
 */
export type LaterJournalTransaction = { id: JournalTransactionId,
/**
 * When it was made, in Unix seconds.
 */
madeAt: number,
/**
 * The titles of the Events it undoes of it.
 */
titles: Array<string>, };

/**
 * An Event an Undo leaves out, by the key of its Event in its Calendar
 * that isn't an Exception, and why. For one side of a move, the key is
 * the side the Undo takes back.
 */
export type LeftOut = { key: CombinedEventKey, reason: LeftOutReason, };

/**
 * Why an Undo leaves out an Event.
 */
export type LeftOutReason = { "kind": "conflict", later_changes: Array<LaterChange>, } | { "kind": "readOnly" } | { "kind": "moveSide", other_side: Unwritable, then: MoveSideTakenBack, };

/**
 * A Journal Event Modification as a Journal Transaction in the Change
 * Journal list, or an Event's History, shows it.
 */
export type ListedJournalEventModification = { journalTransaction: JournalTransactionId, origin: TransactionOrigin,
/**
 * When its Journal Transaction was made, in Unix seconds.
 */
madeAt: number,
/**
 * The Event's title as the change left it, or as it was before the
 * change deleted it.
 */
title: string,
/**
 * The Event's Calendar, likewise.
 */
calendarId: CalendarId, kind: JournalEventModificationKind, undone: boolean,
/**
 * What its Undo undoes, none once it is undone: the Event, with the
 * Event Rows of its UID in the Journal Transaction, where the Journal
 * Transaction is undone one Event at a time, else the whole Journal
 * Transaction.
 */
undo: UndoTarget | null, };

/**
 * A Journal Transaction as the Change Journal list shows it.
 */
export type ListedJournalTransaction = { id: JournalTransactionId, origin: TransactionOrigin,
/**
 * When it was made, in Unix seconds.
 */
madeAt: number,
/**
 * For an undo, the Journal Transaction it was asked to undo; none for
 * one of a Calendar since a given time.
 */
undoes: JournalTransactionId | null,
/**
 * How many Events it changed, counted as Event Rows.
 */
events: number,
/**
 * How many of those are undone.
 */
undoneEvents: number,
/**
 * The Calendars it changed Events in, in the order first changed.
 */
calendarIds: Array<CalendarId>,
/**
 * The first few different titles of its Events, as it left them, or as
 * they were before it deleted them.
 */
titles: Array<string>,
/**
 * Whether its Events can be undone one at a time, as an import's and an
 * Incoming Sync's; a user action's and an undo's are undone only whole
 * (ADR 0009).
 */
undonePerEvent: boolean,
/**
 * Whether undoing it whole changed nothing, every Event skipped; the
 * Undo History passes over it.
 */
undoChangedNothing: boolean, };

/**
 * What taking back the one side of a move that can be written does.
 */
export type MoveSideTakenBack = "restoredInOrigin" | "deletedFromTarget";

/**
 * One dated appearance of an Event in the grid. A single Event has exactly
 * one; Recurring Events get one per date they fall on.
 */
export type Occurrence = {
/**
 * The key of the Event it belongs to: its Recurring Event, or the
 * Exception that changed it.
 */
combinedEventKey: CombinedEventKey, calendarId: CalendarId, title: string, shownTimes: ShownTimes,
/**
 * Which Occurrence of a Recurring Event this is: its original start in
 * the Normal Form (ADR 0012), as text that only the core reads. The
 * commands that take it find the Occurrence's Exception by comparing
 * by Occurrence. None for a single Event, and for an
 * Exception that is an Event of its own: without its Recurring Event,
 * or changing none of its Occurrences.
 */
recurrenceId: string | null,
/**
 * Whether its Event has guests, which makes it read-only (spec:
 * "Attendees"), as [`Event::has_guests`] says.
 */
hasGuests: boolean,
/**
 * Since when its Event has an Unsent Change, an instant in RFC 3339
 * UTC, for the dashed outline (spec: "Event chips stay sparse"); none
 * when it has none. It is its Event's [`Event::unsent_change`]: an
 * Occurrence that an Exception changed has the Exception's, any other
 * Occurrence of a Recurring Event the Recurring Event's.
 */
unsentSince: string | null, };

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
 * Which Occurrences of a Recurring Event a change to one of them changes.
 */
export type Scope = "this" | "thisAndFollowing" | "all";

/**
 * Why the Sender's last try to send the Unsent Changes of a UID didn't
 * send them (new term: Send Failure), kept with them until a send
 * succeeds, for "Not yet synced: <reason>" (spec: "Event details"). It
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
 * Why an undo skips an Event.
 */
export type SkipReason = { "kind": "readOnlyCalendar", calendarId: CalendarId, } | { "kind": "hasGuests" } | { "kind": "notInChangeJournal" } | { "kind": "changedTogetherWith", title: string, };

/**
 * An Event an undo leaves as it is (new term: Skipped Event).
 */
export type SkippedEvent = { title: string, reason: SkipReason, };

/**
 * A Snapshot (ADR 0018, "Snapshots"), by its place in the line.
 */
export type SnapshotId = number & { readonly __brand: "SnapshotId" };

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
 * Where a Snapshot's changes came from (ADR 0018, "Snapshots"), which
 * also decides where they may write; the Change Journal records it for
 * its Journal Transactions until ticket 182. A Backup restore comes with
 * ticket 11, "Stop waiting and mark read-only" with ticket 200.
 */
export type TransactionOrigin = { "kind": "userAction", action: UserAction, } | { "kind": "import" } | { "kind": "undo" } | { "kind": "firstSync" } | { "kind": "incomingSync" };

/**
 * (new term) The answer to an Undo that asks first (ADR 0020, "Asking
 * first"): "Undo the others", which takes back what it can and leaves out
 * the rest, or "… all over the later changes", which takes back, besides,
 * the Events in a Conflict, the state before the Snapshot winning in every
 * Occurrence changed on both sides. Neither writes into a Calendar marked
 * read-only or removed.
 */
export type UndoAnswer = "theOthers" | "allOverTheLaterChanges";

/**
 * What Ctrl+Z and Ctrl+Shift+Z undo next, from the Undo History: the
 * user's own changes, newest first, and the undos made since their last
 * change.
 */
export type UndoHistory = {
/**
 * What Ctrl+Z undoes: the newest Journal Transaction that is a user
 * action, an import or a redo, isn't wholly undone, and whose undo
 * didn't change nothing.
 */
undo: UndoHistoryStep | null,
/**
 * What Ctrl+Shift+Z redoes, by undoing it: the newest undo made since
 * the user's last change that isn't a redo and isn't undone.
 */
redo: UndoHistoryStep | null, };

/**
 * One step of the Undo History.
 */
export type UndoHistoryStep = {
/**
 * The Journal Transaction to undo whole.
 */
journalTransaction: JournalTransactionId,
/**
 * The user action or import the step undoes or redoes, through the
 * undos between, which a toast names; none for an undo of a Calendar
 * since a given time, or of an Incoming Sync.
 */
userChange: ListedJournalTransaction | null, };

/**
 * What an undo did.
 */
export type UndoOutcome = { "kind": "undone", skipped: Array<SkippedEvent>, } | { "kind": "dangerous", danger: DangerousUndo, skipped: Array<SkippedEvent>, };

/**
 * (new term) What a call for an Undo, Ctrl+Z or redo gives back: the Undo
 * made, or, where it would leave out an Event, what it would leave out,
 * with nothing written (ADR 0020, "Asking first").
 */
export type UndoReply = { "kind": "undone" } & Undone | { "kind": "asksFirst" } & AsksFirst;

/**
 * What an undo picks (new term: Undo Target).
 */
export type UndoTarget = { "kind": "journalTransaction", id: JournalTransactionId, } | { "kind": "event", journalTransaction: JournalTransactionId, combinedEventKey: CombinedEventKey, } | { "kind": "calendarSince", calendarId: CalendarId, since: number, };

/**
 * What an Undo took back: the Undo's own Snapshot, the Snapshot it took
 * back and that Snapshot's origin, which its toast names.
 */
export type Undone = { undo: SnapshotId, takenBack: SnapshotId, origin: TransactionOrigin, };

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
