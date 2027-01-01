import { tick } from 'svelte';
import type { CoreApi } from '../core/CoreApi';
import { isErrorCode } from '../core/types';
import type {
  Account,
  Calendar,
  CalendarId,
  ErrorCode,
  Occurrence,
  OccurrenceDetails,
  OccurrenceIdentity,
  OccurrenceReference,
  Settings,
  SettingsUpdate,
  SidebarState,
  Signal,
  ChangesToServer,
  SyncStatuses,
} from '../core/types';
import { errorText, startupText, t } from '../i18n';
import { dateChanged, opening, type Navigation } from './navigation';
import { NewestRead } from './newestRead';
import { sameIdentity } from './occurrenceIdentity';
import { logFailure } from './logFailure';
import { DEFAULT_SETTINGS } from './settings';
import { heldBack, SyncingDelay } from './syncDisplay.svelte';
import type { VisibleRange } from './shownTimes';

/**
 * Why an Event, or an Occurrence of it, in `calendar` can't be edited, as
 * the core would refuse it; undefined when it can, or when only a Calendar
 * not read yet could say (spec: "Writability", "Attendees"). A Read-only
 * Calendar is named first, as the user can change that in FreeCal. Only a
 * hint for disabling or hiding actions: the core decides (`ReadOnly` in
 * `core/src/read_only.rs`), and the window shows its refusal when this is
 * wrong.
 */
export function whyReadOnly(
  calendar: Calendar | undefined,
  hasGuests: boolean,
): Extract<ErrorCode['code'], 'calendarReadOnly' | 'eventHasGuests'> | undefined {
  if (calendar?.readOnly === true) return 'calendarReadOnly';
  if (hasGuests) return 'eventHasGuests';
  return undefined;
}

/**
 * Whether an Event, or an Occurrence of it, in `calendar` can be edited, as
 * `whyReadOnly` says: not while its Calendar isn't read yet.
 */
export function canEdit(calendar: Calendar | undefined, hasGuests: boolean): boolean {
  return calendar !== undefined && whyReadOnly(calendar, hasGuests) === undefined;
}

/**
 * Whether `calendar` comes from a server Account among `accounts`: such a
 * Calendar is removed rather than deleted, and an Undo there is also on the
 * server.
 */
export function fromServer(accounts: Account[], calendar: Calendar | undefined): boolean {
  const account = accounts.find((account) => account.id === calendar?.accountId);
  return account !== undefined && account.provider !== 'local';
}

/** The Accounts and Calendars, as last read together (Directory, new term). */
export interface Directory {
  accounts: Account[];
  calendars: Calendar[];
}

/**
 * Whether the grid marks `occurrence` for `selected`, the Occurrence
 * Identity of what the details or the editor show (`WindowDialogs.selected`):
 * that Occurrence alone, as no Recurring Event is opened whole (ADR 0020).
 */
export function marks(selected: OccurrenceIdentity | undefined, occurrence: Occurrence): boolean {
  return selected !== undefined && sameIdentity(selected, occurrence.reference.identity);
}

/** The read an open editor started from, while the model watches it (`watchRead`). */
interface WatchedRead {
  reference: OccurrenceReference;
  /** Runs once when that read is no longer current. */
  onstale: () => void;
}

/** The details of the Selection Key are open, as the window told the model (Open Details). */
interface OpenDetails {
  /**
   * Runs when the details can't be read any more: their Event was deleted
   * (`eventNotFound`), or it no longer has the Occurrence, as when a single
   * Event started repeating (`occurrenceNotFound`).
   */
  ongone: () => void;
}

/**
 * What the window shows, kept current (spec: "Signals"): the Accounts and
 * Calendars, the Sync Statuses, the Occurrences in view, the details of
 * the Occurrence open, today and the view, the sidebar and the settings.
 * It only reads; changes go through the core and come back as Signals,
 * except the window's own view, sidebar and settings, which it shows at once
 * and writes in the background. Read its fields as `model.x`; destructuring
 * them loses their reactivity.
 */
export class WindowModel {
  /** Why FreeCal couldn't start, in words, for the startup error screen. */
  #startupReason = $state<string>();
  #settings = $state<Settings>({ ...DEFAULT_SETTINGS });
  #settingsFailure = $state<string>();
  #startAtLoginPending = $state(false);
  #today = $state<Temporal.PlainDate>();
  #navigation = $state<Navigation>();
  #viewSaveFailure = $state<string>();
  #sidebar = $state<SidebarState>();
  #sidebarSaveFailure = $state<string>();
  #directory = $state<Directory>();
  /** The Sync Status of every server Account and Calendar, as last read. */
  #syncStatuses = $state<SyncStatuses>();
  readonly #syncingDelay = new SyncingDelay();
  #shownSyncStatuses = $derived(this.#syncStatuses && this.#syncingDelay.shown(this.#syncStatuses));
  #readFailure = $state<string>();
  #range: VisibleRange | undefined;
  #occurrences = $state<Occurrence[]>([]);
  #selectionKey = $state<OccurrenceIdentity>();
  #details = $state<OpenDetails>();
  /** The read the open editor started from, while `watchRead` watches it. */
  #watched: WatchedRead | undefined;
  #opened = $state<OccurrenceDetails>();

  readonly #directoryRead = new NewestRead();
  readonly #syncStatusesRead = new NewestRead();
  readonly #occurrencesRead = new NewestRead();
  readonly #detailsRead = new NewestRead();

  /** How many hold back a "Date changed" now, such as the grid's press. */
  #holds = 0;
  /** Whether a "Date changed" came while held back, and waits for the last release. */
  #dateChangeHeld = false;

  readonly #core: CoreApi;

  constructor(core: CoreApi) {
    this.#core = core;
  }

  get startupReason() {
    return this.#startupReason;
  }
  get settings() {
    return this.#settings;
  }
  /** Why the last settings write failed, until one succeeds or the settings open again. */
  get settingsFailure() {
    return this.#settingsFailure;
  }
  /**
   * Whether the desktop is still being asked to change start at login, which
   * may show the user a dialog first. A second change meanwhile could reach
   * the desktop and the Local Store in different orders.
   */
  get startAtLoginPending() {
    return this.#startAtLoginPending;
  }
  get today() {
    return this.#today;
  }
  get navigation() {
    return this.#navigation;
  }
  get viewSaveFailure() {
    return this.#viewSaveFailure;
  }
  get sidebar() {
    return this.#sidebar;
  }
  get sidebarSaveFailure() {
    return this.#sidebarSaveFailure;
  }
  get directory() {
    return this.#directory;
  }
  /** The Sync Statuses as shown, with a routine sync's Syncing held back for a moment. */
  get syncStatuses() {
    return this.#shownSyncStatuses;
  }
  /** Why the last read of what the window shows failed. */
  get readFailure() {
    return this.#readFailure;
  }
  /** The Occurrences of the visible range. */
  get occurrences() {
    return this.#occurrences;
  }
  /** The details open, of the Selection Key, as last read. */
  get opened() {
    return this.#opened;
  }
  /** The Selection Key: the Occurrence Identity the details or the editor are open on. */
  get selectionKey() {
    return this.#selectionKey;
  }

  /**
   * Starts FreeCal's window: the startup failure, else subscribing to the
   * Signals, the settings and showing the window, then what it shows.
   * Returns the function that stops it.
   */
  start(): () => void {
    let stopped = false;
    let unsubscribe: (() => void) | undefined;

    const start = async () => {
      const failure = await this.#core.startupFailure();
      if (failure) return this.#failStartup(startupText(failure));
      // Subscribe first, then read, so that no change falls in the gap.
      const stop = await this.#core.subscribe((signal) => {
        if (!stopped) this.#onSignal(signal);
      });
      if (stopped) return stop();
      unsubscribe = stop;
      // The window shows once its appearance is known, so that it never
      // flashes the wrong theme.
      this.#settings = await this.#core.settings();
      await tick();
      this.#showWindow();
      const [currentDate, view, sidebar] = await Promise.all([
        this.#core.today(),
        this.#core.lastUsedView(),
        this.#core.sidebar(),
        this.#readDirectory(),
        this.#readSyncStatuses(),
      ]);
      // A "Date changed" that came in meanwhile is newer.
      this.#today ??= currentDate;
      this.#sidebar = sidebar;
      this.#navigation = opening(view, this.#today);
    };

    start().catch((error) => {
      // Should the shell not hear of it, closing the window keeps FreeCal in
      // the background, which the user can still quit from the tray.
      this.#core
        .windowFailedToStart()
        .catch(logFailure(this.#core, 'Telling the shell the window failed to start failed'));
      // Drawn with the default settings.
      this.#failStartup(t('app.loadFailed', { error: errorText(error) }));
    });
    return () => {
      stopped = true;
      unsubscribe?.();
      this.#syncingDelay.stop();
    };
  }

  /** Shows what `next` says, remembering a changed view as the last-used one. */
  navigate(next: Navigation) {
    if (next.view !== this.#navigation?.view) {
      this.#core.setLastUsedView(next.view).then(
        () => (this.#viewSaveFailure = undefined),
        (error) => (this.#viewSaveFailure = t('app.viewSaveFailed', { error: errorText(error) })),
      );
    }
    this.#navigation = next;
  }

  /** Shows the sidebar as `next` says and remembers it straight away. */
  changeSidebar(next: SidebarState) {
    this.#sidebar = next;
    this.#core.setSidebar(next).then(
      () => (this.#sidebarSaveFailure = undefined),
      (error) =>
        (this.#sidebarSaveFailure = t('app.sidebarSaveFailed', { error: errorText(error) })),
    );
  }

  toggleSidebar() {
    if (this.#sidebar) this.changeSidebar({ ...this.#sidebar, shown: !this.#sidebar.shown });
  }

  /** Writes one changed setting; it has taken effect before the core answers. */
  changeSettings(update: SettingsUpdate) {
    this.#settings = { ...this.#settings, ...update };
    const startAtLogin = update.startAtLogin !== undefined;
    if (startAtLogin) this.#startAtLoginPending = true;
    this.#core
      .updateSettings(update)
      .then(
        () => (this.#settingsFailure = undefined),
        (error) => {
          this.#settingsFailure = t('settings.saveFailed', { error: errorText(error) });
          // Back to what the Local Store kept, so that the window doesn't show
          // a setting it won't open with next time.
          this.#core.settings().then(
            (stored) => (this.#settings = stored),
            () =>
              (this.#settingsFailure = t('settings.saveAndReadBackFailed', {
                error: errorText(error),
              })),
          );
        },
      )
      .finally(() => {
        if (startAtLogin) this.#startAtLoginPending = false;
      });
  }

  /** Forgets why the last settings write failed, as the settings open afresh. */
  forgetSettingsFailure() {
    this.#settingsFailure = undefined;
  }

  /** The grid shows `range` now; reads its Occurrences. */
  showRange(range: VisibleRange) {
    this.#range = range;
    this.#readOccurrences().catch(this.#reportRead);
  }

  /**
   * The details of `selectionKey` are open: reads them now and again on
   * each change. `ongone` runs when they can't be read any more.
   */
  openDetails(selectionKey: OccurrenceIdentity, ongone: () => void) {
    this.#selectionKey = selectionKey;
    this.#details = { ongone };
    this.#opened = undefined;
    // No failure: it reports its own (`#readOpenedDetails`).
    void this.#readOpenedDetails();
  }

  /** The details are closed; the Selection Key stays until `select` changes it, as for the editor. */
  closeDetails() {
    this.#details = undefined;
    this.#opened = undefined;
  }

  /**
   * Watches the read that gave `reference`, for the editor open on it: asks
   * the core now and again on each change whether it is still current, and
   * runs `onstale` once when it isn't, which ends the watch.
   */
  watchRead(reference: OccurrenceReference, onstale: () => void) {
    this.#watched = { reference, onstale };
    this.#checkWatchedRead();
  }

  /** Ends the watch; an answer still to come is dropped. */
  unwatchRead() {
    this.#watched = undefined;
  }

  /** What the details or the editor are open on now, none when neither is. */
  select(selectionKey: OccurrenceIdentity | undefined) {
    this.#selectionKey = selectionKey;
  }

  /**
   * Holds back a "Date changed", so that the view doesn't move under the
   * user, as during a press on the grid. Returns the release; once the last
   * holder has released, the view follows a "Date changed" that came
   * meanwhile.
   */
  hold(): () => void {
    this.#holds++;
    let released = false;
    return () => {
      if (released) return;
      released = true;
      this.#holds--;
      if (this.#holds === 0 && this.#dateChangeHeld) {
        this.#dateChangeHeld = false;
        this.#followToday();
      }
    };
  }

  /** Shows the startup error screen, saying `reason`. */
  #failStartup(reason: string) {
    this.#startupReason = reason;
    this.#showWindow();
  }

  /**
   * Shows the window, which starts hidden. Should that fail, the shell shows
   * it a few seconds later anyway.
   */
  #showWindow() {
    this.#core.showWindow().catch(logFailure(this.#core, 'Showing the window failed'));
  }

  #onSignal(signal: Signal) {
    switch (signal.kind) {
      case 'calendarsChanged':
        // Everything shown depends on the Calendars.
        this.#readDirectory().catch(this.#reportRead);
        this.#readSyncStatuses().catch(this.#reportRead);
        this.#readOccurrences().catch(this.#reportRead);
        // No failure: it reports its own (`#readOpenedDetails`).
        void this.#readOpenedDetails();
        this.#checkWatchedRead();
        break;
      case 'occurrencesChanged':
        // The open details and the grid show the new state; an open editor
        // keeps its draft and says so if its Event changed.
        this.#readOccurrences().catch(this.#reportRead);
        // No failure: it reports its own (`#readOpenedDetails`).
        void this.#readOpenedDetails();
        this.#checkWatchedRead();
        break;
      case 'dateChanged':
        this.#today = Temporal.PlainDate.from(signal.date);
        this.#followToday();
        break;
      case 'accountSyncStatusChanged':
      case 'calendarSyncStatusChanged':
        // Read whole, as the overall status comes with them.
        this.#readSyncStatuses().catch(this.#reportRead);
        break;
    }
  }

  /** Moves the view to a new today if it tracks it and nothing holds it back. */
  #followToday() {
    if (this.#holds > 0) {
      this.#dateChangeHeld = true;
    } else if (this.#navigation && this.#today) {
      this.#navigation = dateChanged(this.#navigation, this.#today);
    }
  }

  #reportRead = (error: unknown) => {
    this.#readFailure = errorText(error);
  };

  #readDirectory() {
    return this.#directoryRead.run(
      () => Promise.all([this.#core.listAccounts(), this.#core.listCalendars()]),
      ([accounts, calendars]) => {
        this.#directory = { accounts, calendars };
        this.#readFailure = undefined;
      },
    );
  }

  /**
   * What the Mass-Change Guard holds back in the Calendar `id`, undefined when
   * it isn't paused (see {@link heldBack}).
   */
  heldBackIn(id: CalendarId): ChangesToServer | undefined {
    const calendar = this.#syncStatuses?.calendars.find((status) => status.calendarId === id);
    return heldBack(calendar?.report);
  }

  /** Reads the Sync Statuses again, where the core said they aren't what the window shows. */
  async rereadSyncStatuses() {
    await this.#readSyncStatuses().catch(this.#reportRead);
  }

  #readSyncStatuses() {
    return this.#syncStatusesRead.run(
      () => this.#core.syncStatuses(),
      (statuses) => (this.#syncStatuses = statuses),
    );
  }

  /**
   * Asks whether the read watched is still current. A failure is shown as a
   * failed read of the details is; the core still checks the read on Save.
   */
  #checkWatchedRead() {
    const watched = this.#watched;
    if (!watched) return;
    this.#core.isReadCurrent(watched.reference).then(
      (current) => {
        if (current || this.#watched !== watched) return;
        this.#watched = undefined;
        watched.onstale();
      },
      (error: unknown) => {
        // An editor closed since needs no answer.
        if (this.#watched === watched) this.#reportRead(error);
      },
    );
  }

  async #readOccurrences() {
    const range = this.#range;
    if (!range) return;
    await this.#occurrencesRead.run(
      () => this.#core.listOccurrences(range.from, range.to),
      (found) => (this.#occurrences = found),
    );
  }

  /**
   * Reads the open details again: says they are gone once the core no
   * longer finds their Occurrence, else shows a failed read as the grid's
   * are, so it never rejects. An answer for a Selection Key that has changed
   * since is dropped.
   */
  async #readOpenedDetails() {
    const details = this.#details;
    const selectionKey = this.#selectionKey;
    if (!details || !selectionKey) return;
    const current = () => this.#details === details && this.#selectionKey === selectionKey;
    try {
      await this.#detailsRead.run(
        () => this.#core.occurrenceDetails(selectionKey),
        (read) => {
          if (current()) this.#opened = read;
        },
      );
    } catch (error) {
      if (!current()) return;
      // Their Event or its Occurrence gone closes them; any other failure
      // leaves the details as last read, with the read failure shown.
      if (isErrorCode(error, 'eventNotFound') || isErrorCode(error, 'occurrenceNotFound')) {
        details.ongone();
      } else this.#reportRead(error);
    }
  }
}
