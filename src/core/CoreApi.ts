import type {
  Account,
  AccountId,
  AddedAccount,
  AvailableCalendar,
  Calendar,
  CalendarId,
  ChangesToServer,
  EventEntryId,
  EventHistoryLine,
  ErrorCode,
  EventDraft,
  ExceptionCounts,
  ExistingEvents,
  ImportOutcome,
  ImportSummary,
  Occurrence,
  OccurrenceDetails,
  OccurrenceIdentity,
  OccurrenceReference,
  ScopeChoice,
  Settings,
  SettingsUpdate,
  SidebarState,
  Signal,
  SnapshotId,
  SyncStatuses,
  UndoReply,
  View,
  ShownTimes,
} from './types';

/**
 * The core application interface. The frontend talks only to this. A method
 * that fails rejects with an `ErrorCode`, which `errorText` puts into words.
 */
export interface CoreApi {
  /**
   * Why FreeCal couldn't start, such as another running FreeCal holding the
   * Local Store, or `null` when it started. Asked before anything else: after
   * a startup failure every other read fails.
   */
  startupFailure(): Promise<ErrorCode | null>;
  /** Starts receiving Signals. Subscribe before reading state, so that nothing falls in the gap. */
  subscribe(onSignal: (signal: Signal) => void): Promise<() => void>;
  /** The current local date. */
  today(): Promise<Temporal.PlainDate>;
  /** The view FreeCal opens in: month on first launch, then the last-used one. */
  lastUsedView(): Promise<View>;
  setLastUsedView(view: View): Promise<void>;
  /** The sidebar as it was left: on first launch shown at the default width. */
  sidebar(): Promise<SidebarState>;
  setSidebar(sidebar: SidebarState): Promise<void>;
  /** The settings of the Settings dialog. */
  settings(): Promise<Settings>;
  /** Changes the settings `update` gives and keeps the others; returns them all as they are now. */
  updateSettings(update: SettingsUpdate): Promise<Settings>;
  listAccounts(): Promise<Account[]>;
  /**
   * Adds a CalDAV Account once its server at `url` accepts the username and
   * password, which go into the system keyring. Resolves to it with the
   * Calendars its server offers; stores nothing when that fails.
   */
  addCalDavAccount(url: string, username: string, password: string): Promise<AddedAccount>;
  /** A server Account's Available Calendars, asked from its server each time. */
  availableCalendars(accountId: AccountId): Promise<AvailableCalendar[]>;
  /**
   * Adds Available Calendars of a server Account, by their `url`, all or
   * none. Resolves once they are stored, still empty: each one's Sync Status
   * says whether its First Sync has finished, and how it failed.
   */
  addCalendars(accountId: AccountId, urls: string[]): Promise<Calendar[]>;
  /**
   * Removes a server Account with its Calendars from FreeCal and deletes its
   * password from the keyring. Nothing changes on the server.
   */
  removeAccount(id: AccountId): Promise<void>;
  /** Every Calendar of every Account, in the order they were added. */
  listCalendars(): Promise<Calendar[]>;
  /**
   * The Sync Status of every server Account and Calendar, with the overall
   * status. The Local Account and its Calendars have none. "Sync status
   * changed" says when it changes.
   */
  syncStatuses(): Promise<SyncStatuses>;
  /**
   * Sync now: syncs the server Account `accountId`, or every server Account
   * with `null`, as started by the user. Resolves at once; "Sync status
   * changed" tells how it goes.
   */
  syncNow(accountId: AccountId | null): Promise<void>;
  /**
   * "Send" on the paused Calendar `id`, in the dialog that showed the numbers
   * `shown`: syncs it, as started by the user, and resolves once that ended.
   * Where it would now change or delete more on the server than `shown` says,
   * it sends nothing, the Calendar stays Paused, and this resolves to its new
   * numbers; to `null` where nothing is held back any more. Rejects with `calendarNotPaused` where it isn't paused any more, and with the
   * failure of the sync, which "Sync status changed" tells too.
   */
  sendPaused(id: CalendarId, shown: ChangesToServer): Promise<ChangesToServer | null>;
  /**
   * Tries to send every Unsent Change before quitting, for at most a few
   * seconds, and resolves to the Sync Statuses then: their Unsent Changes
   * are those still waiting, and their states say why.
   */
  sendBeforeQuit(): Promise<SyncStatuses>;
  /**
   * Calls `onAsked` each time Quit in the tray, or closing the window where
   * that quits, is chosen while Unsent Changes wait: the shell shows the
   * window, or keeps it open, for the window to quit as Quit in the main
   * menu does. Resolves to a function that stops it.
   */
  onQuitAsked(onAsked: () => void): Promise<() => void>;
  /** Creates a Calendar in the Local Account. `colour` is `#rrggbb`. */
  createCalendar(accountId: AccountId, name: string, colour: string): Promise<Calendar>;
  renameCalendar(id: CalendarId, name: string): Promise<void>;
  recolourCalendar(id: CalendarId, colour: string): Promise<void>;
  /** Deletes a Local Calendar with all its Events. */
  deleteCalendar(id: CalendarId): Promise<void>;
  /**
   * Removes a server Account's Calendar from FreeCal with its local Events.
   * It stays on the server, where it is an Available Calendar again.
   */
  removeCalendar(id: CalendarId): Promise<void>;
  setCalendarShown(id: CalendarId, shown: boolean): Promise<void>;
  /**
   * Marks a Calendar read-only in FreeCal, or unmarks it. One the server
   * reports read-only stays read-only whatever the mark.
   */
  setCalendarReadOnly(id: CalendarId, readOnly: boolean): Promise<void>;
  /** Shows this Calendar and hides every other Calendar in all Accounts. */
  showOnlyCalendar(id: CalendarId): Promise<void>;
  /**
   * The Occurrences of shown Calendars on the dates `from` up to `to`
   * (exclusive), in the Display Time Zone and ordered by start.
   */
  listOccurrences(from: Temporal.PlainDate, to: Temporal.PlainDate): Promise<Occurrence[]>;
  /**
   * The details of the Occurrence `identity`, everything its details and
   * editor show, in one read, with its own times and Occurrence Kind.
   * Rejects with `eventNotFound` where its Event is gone, and with
   * `occurrenceNotFound` where the Event is current but the identity names
   * none of its Occurrences, a Recurring Event's ID alone included.
   */
  occurrenceDetails(identity: OccurrenceIdentity): Promise<OccurrenceDetails>;
  /**
   * Whether the Occurrence `reference` names is still as it was read:
   * `false` where it changed or was deleted since, so that a change by
   * `reference` is refused. The open editor asks it.
   */
  isReadCurrent(reference: OccurrenceReference): Promise<boolean>;
  /**
   * An Event's History: one line per Version Span, newest first, each with
   * when and how its Snapshot was made and the Field Groups that differ
   * from the line before; for an Exception, its Recurring Event's from before it
   * follow. It has no undo. A deleted Event's ID reads its History too.
   */
  eventHistory(id: EventEntryId): Promise<EventHistoryLine[]>;
  /** Creates an Event in a writable Calendar; answers the new Event Entry's ID. */
  createEvent(draft: EventDraft): Promise<EventEntryId>;
  /**
   * Changes a single Event or an Exception alone, given by the Occurrence
   * Reference its details or its `Occurrence` has, possibly moving it to
   * another writable Calendar. A repeat rule left as the Event's `repeat`
   * keeps its stored rule. A Recurring Event is changed in a scope from one
   * of its Occurrences; one handed here, or an Occurrence of its rule, is
   * a bug that stops FreeCal. Answers the Event's ID afterwards, a new one
   * after a move to another Calendar. Rejects with `changedSinceRead`,
   * writing nothing, where it changed or was deleted since the read (a Stale
   * Edit, ADR 0027).
   */
  editEvent(reference: OccurrenceReference, draft: EventDraft): Promise<EventEntryId>;
  /**
   * Moves an Event to another time, as a drag or a resize in the grid does,
   * and leaves everything else as it is, given, answered and
   * refused as for `editEvent`.
   */
  rescheduleEvent(reference: OccurrenceReference, shownTimes: ShownTimes): Promise<EventEntryId>;
  /**
   * Changes one Occurrence of a Recurring Event, given by the Occurrence
   * Reference its details or its `Occurrence` has, in the scope `choice`
   * names: alone, with every later one,
   * or with all of them. What the user changed is what differs from the
   * Occurrence as it was. Exceptions in the scope keep what they changed on
   * their own, unless `choice` asks for them to take the change as well, and
   * those whose Occurrence the change drops are removed or kept as single
   * Events as it says. Answers the ID of the Event the Occurrence belongs
   * to afterwards, such as the Exception it became. Rejects with
   * `changedSinceRead` if the Occurrence changed since the read, and for the
   * wider scopes also if any Event Entry of the Event changed since the
   * Snapshot of the counts `choice` hands back.
   */
  editOccurrence(
    reference: OccurrenceReference,
    choice: ScopeChoice,
    draft: EventDraft,
  ): Promise<EventEntryId>;
  /** Moves one Occurrence of a Recurring Event to another time as `choice` says, as a drag or a resize does. */
  rescheduleOccurrence(
    reference: OccurrenceReference,
    choice: ScopeChoice,
    shownTimes: ShownTimes,
  ): Promise<EventEntryId>;
  /**
   * The Exceptions with values of their own the edit `draft` of one
   * Occurrence, given as for `editOccurrence`, reaches in each scope besides
   * the Occurrence itself: those that stay and those whose Occurrence it
   * drops. `null` when the edit can only be to the Occurrence alone, with no
   * Scope Prompt, as for an Exception that names no Occurrence of its rule.
   * The counts carry the Snapshot of their read, which a choice of a wider
   * scope hands back. Rejects with `changedSinceRead` where the
   * Occurrence changed since it was read, as `editOccurrence` does.
   */
  exceptionCounts(
    reference: OccurrenceReference,
    draft: EventDraft,
  ): Promise<ExceptionCounts | null>;
  /** The `exceptionCounts` of a move of one Occurrence, as `rescheduleOccurrence` would make it. */
  rescheduleExceptionCounts(
    reference: OccurrenceReference,
    shownTimes: ShownTimes,
  ): Promise<ExceptionCounts | null>;
  /**
   * Deletes an Event, given by the Occurrence Reference its details or one
   * of its Occurrences has; for a Recurring Event or an Exception of the
   * kind Exception, the whole Recurring Event, with Exceptions made since
   * the read too. One of the kind single goes alone. Rejects with
   * `changedSinceRead` as `editOccurrence` does.
   */
  deleteEvent(reference: OccurrenceReference): Promise<void>;
  /**
   * Deletes one Occurrence of a Recurring Event, given by the Occurrence
   * Reference its details or its `Occurrence` has, and leaves the rest of
   * the Recurring Event in place. Rejects with `changedSinceRead` as
   * `editOccurrence` does.
   */
  deleteOccurrence(reference: OccurrenceReference): Promise<void>;
  /**
   * Asks the user for an `.ics` or `.zip` file to import through the system's
   * file dialog, with the dialog's `title` and the name of its file `filter`,
   * and reads it. Resolves to the file's name, or `null` when the user
   * cancels. The shell holds the file; the window never sees its path.
   */
  pickImportFile(title: string, filter: string): Promise<string | null>;
  /** Previews importing the picked file into a Calendar. Changes no Events. */
  previewImport(calendarId: CalendarId): Promise<ImportSummary>;
  /**
   * Imports the picked file into a writable Calendar, doing with the Events
   * it already has (same UID) what `existing` says, as one Snapshot.
   * Afterwards no file is picked.
   */
  runImport(calendarId: CalendarId, existing: ExistingEvents): Promise<ImportOutcome>;
  /** Lets go of the picked file without importing it. */
  discardImport(): Promise<void>;
  /**
   * Ctrl+Z (ADR 0027): takes back the newest of the user's own changes and
   * redos not taken back yet, whole, or says why it is blocked, writing nothing.
   */
  ctrlZ(): Promise<UndoReply>;
  /** Redo: takes back the newest Undo not taken back yet, as `ctrlZ` does. */
  redo(): Promise<UndoReply>;
  /** Opens an `http(s)://` or `mailto:` link in the system browser. */
  openLink(url: string): Promise<void>;
  /** The app's name: `FreeCal`, or `FreeCal Dev` for a build from the repository. */
  appName(): Promise<string>;
  /** FreeCal's version, such as `0.1.0`. */
  version(): Promise<string>;
  /**
   * Shows the window, which starts hidden so that it never flashes the wrong
   * theme. Called once the appearance is known, or that it can't be.
   */
  showWindow(): Promise<void>;
  /**
   * The window shows the startup error screen although FreeCal started, as
   * when its first reads failed, so that closing it quits FreeCal instead
   * of keeping it in the background.
   */
  windowFailedToStart(): Promise<void>;
  /**
   * Writes a `warn` Log line for the window, which can't write the Log
   * itself: `text` says what failed that the window went on from (ADR 0021,
   * "The window's Log lines"). Use `logFailure` (`src/lib/logFailure.ts`).
   */
  logWindowFailure(text: string): Promise<void>;
  /** Ends FreeCal, also when it would otherwise keep running in the background. */
  quit(): Promise<void>;
}
