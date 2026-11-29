import type {
  Account,
  AccountId,
  AddedAccount,
  AvailableCalendar,
  Calendar,
  CalendarId,
  Changed,
  CombinedEventKey,
  DangerousUndo,
  Event,
  ErrorCode,
  EventDraft,
  ExceptionCounts,
  ExistingEvents,
  ImportOutcome,
  ImportSummary,
  JournalTransactionId,
  ListedJournalEventModification,
  ListedJournalTransaction,
  Occurrence,
  Scope,
  Settings,
  SettingsUpdate,
  SidebarState,
  Signal,
  SyncStatuses,
  UndoHistory,
  UndoOutcome,
  UndoTarget,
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
   * none. Resolves once each one's first sync has pulled its Events; until
   * then the Calendar's Sync Status says so. Should a first sync fail, the
   * Calendars stay added and this rejects.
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
   * Tries to send every Unsent Change before quitting, for at most a few
   * seconds, and resolves to the Sync Statuses then: their Unsent Changes
   * are those still waiting, and their states say why.
   */
  sendBeforeQuit(): Promise<SyncStatuses>;
  /**
   * Calls `onAsked` each time closing the window would quit while Unsent
   * Changes wait: the shell keeps the window open for the window to quit as
   * Quit in the main menu does. Resolves to a function that stops it.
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
  /** An Event with everything its details and editor show. */
  event(combinedEventKey: CombinedEventKey): Promise<Event>;
  /**
   * Creates an Event in a writable Calendar. Each change to Events comes
   * back with its Journal Transaction, which undoes it, or `null` when it
   * changed nothing.
   */
  createEvent(draft: EventDraft): Promise<Changed<Event>>;
  /**
   * Changes an Event, possibly moving it to another writable Calendar. A
   * repeat rule left as the Event's `repeat` keeps its stored rule. A
   * Recurring Event changes as a whole, an Exception alone.
   */
  editEvent(combinedEventKey: CombinedEventKey, draft: EventDraft): Promise<Changed<Event>>;
  /**
   * Moves an Event to another time, as a drag or a resize in the grid does,
   * and leaves everything else as it is.
   */
  rescheduleEvent(
    combinedEventKey: CombinedEventKey,
    shownTimes: ShownTimes,
  ): Promise<Changed<Event>>;
  /**
   * Changes one Occurrence of a Recurring Event, given by its Event's Combined Event Key and
   * `recurrenceId`, in `scope`: alone, with every later one, or with all of
   * them. What the user changed is what differs from the Occurrence as it
   * was. Exceptions in the scope keep what they changed on their own, unless
   * `exceptionsToo` asks for them to take the change as well. Resolves to the
   * Occurrence as it is now.
   */
  editOccurrence(
    combinedEventKey: CombinedEventKey,
    recurrenceId: string,
    scope: Scope,
    exceptionsToo: boolean,
    draft: EventDraft,
  ): Promise<Changed<Occurrence>>;
  /** Moves one Occurrence of a Recurring Event to another time in `scope`, as a drag or a resize does. */
  rescheduleOccurrence(
    combinedEventKey: CombinedEventKey,
    recurrenceId: string,
    scope: Scope,
    exceptionsToo: boolean,
    shownTimes: ShownTimes,
  ): Promise<Changed<Occurrence>>;
  /**
   * How many Exceptions with values of their own a change to one Occurrence,
   * given as for `editOccurrence`, reaches in each scope besides the
   * Occurrence itself: those whose title, location, description or time
   * differs from what the Recurring Event gives them.
   */
  exceptionCounts(
    combinedEventKey: CombinedEventKey,
    recurrenceId: string,
  ): Promise<ExceptionCounts>;
  /**
   * Deletes an Event; for a Recurring Event or one of its Exceptions, the
   * whole Recurring Event.
   */
  deleteEvent(combinedEventKey: CombinedEventKey): Promise<Changed<null>>;
  /**
   * Deletes one Occurrence of a Recurring Event, given by its Event's Combined Event Key and
   * `recurrenceId`, and leaves the rest of the Recurring Event in place.
   */
  deleteOccurrence(
    combinedEventKey: CombinedEventKey,
    recurrenceId: string,
  ): Promise<Changed<null>>;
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
   * it already has (same UID) what `existing` says, as one Journal Transaction.
   * Afterwards no file is picked.
   */
  runImport(calendarId: CalendarId, existing: ExistingEvents): Promise<ImportOutcome>;
  /** Lets go of the picked file without importing it. */
  discardImport(): Promise<void>;
  /**
   * Undoes a Journal Transaction, or one Event of an import's or a sync's,
   * with the later changes of its Events first, newest first. Events it
   * can't undo are skipped and named. A Dangerous Undo changes nothing and
   * says why, unless `approved` is the danger it has. A Journal Event
   * Modification is undone once; the undo is a Journal Transaction itself,
   * which redoes it.
   */
  undo(target: UndoTarget, approved: DangerousUndo | null): Promise<Changed<UndoOutcome>>;
  /** The Change Journal list: every Journal Transaction, newest first. */
  changeJournal(): Promise<ListedJournalTransaction[]>;
  /** The Events a Journal Transaction changed, in that order, each with what its Undo undoes. */
  journalTransactionEvents(id: JournalTransactionId): Promise<ListedJournalEventModification[]>;
  /**
   * An Event's History: the changes to it, a Recurring Event with its
   * Exceptions, newest first, each with what its Undo undoes.
   */
  eventHistory(combinedEventKey: CombinedEventKey): Promise<ListedJournalEventModification[]>;
  /**
   * What Ctrl+Z undoes and Ctrl+Shift+Z redoes next, from the Undo History,
   * each step with the user change it is about.
   */
  undoHistory(): Promise<UndoHistory>;
  /** Opens an `http(s)://` or `mailto:` link in the system browser. */
  openLink(url: string): Promise<void>;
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
