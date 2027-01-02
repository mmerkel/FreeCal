import type { CoreApi } from '../core/CoreApi';
import {
  isErrorCode,
  type Calendar,
  type CalendarId,
  type ChangesToServer,
  type EventDraft,
  type ExceptionCounts,
  type ScopeChoice,
  type ExistingEvents,
  type Occurrence,
  type OccurrenceIdentity,
  type OccurrenceReference,
  type ShownTimes,
  type UndoReply,
} from '../core/types';
import { errorText, t, tCount, titleText } from '../i18n';
import { logFailure } from './logFailure';
import { sameRepeat } from './repeat';
import type { ScopeChange } from './ScopeDialog.svelte';
import { blockedText, undoneText } from './undoTexts';
import { unsentAtQuit, unsentCount, type UnsentAtQuit } from './unsent';
import { canEdit, whyReadOnly, type WindowModel } from './windowModel.svelte';

/**
 * What is open over the grid, if anything. `details` and `editing` are
 * open on the Window Model's Selection Key, which the details are read by;
 * the grid marks `WindowDialogs.selected`.
 */
type Open =
  | {
      kind: 'details';
      /** Whether a delete from these details runs, so that another click on Delete does nothing. */
      deleting: boolean;
    }
  | {
      kind: 'editing';
      draft: EventDraft;
      customRepeat: boolean;
      repeatable: boolean;
      /**
       * The Occurrence Reference of the details the editor started from,
       * one read, which Save changes by and whose Occurrence Kind says whether
       * it asks the Scope Prompt.
       */
      reference: OccurrenceReference;
      /**
       * Whether the Event changed or was deleted since that read, so that the
       * draft can't be saved any more (ADR 0027). Once so, it stays.
       */
      changedMeanwhile: boolean;
    }
  | { kind: 'creating'; draft: EventDraft }
  | { kind: 'importing'; file: string; calendarId: CalendarId }
  /** Asks whether to send what the Mass-Change Guard held back in `calendar`, `changes` on opening. */
  | {
      kind: 'reviewingPaused';
      calendar: Calendar;
      changes: ChangesToServer;
      /** Whether it opened again after a "Send" that sent nothing, as a number had grown. */
      nothingSent: boolean;
    }
  | { kind: 'notice'; title: string; body: string }
  | { kind: 'settings' }
  | { kind: 'about' };

/**
 * Whether a change to the Occurrence with the Occurrence Reference
 * `reference` asks the Scope Prompt: an Occurrence of the rule's and an
 * Exception's, by its Occurrence Kind alone, as no Recurring Event is changed
 * whole (ADR 0020); one of the kind single asks none.
 */
function asksScope({ kind }: OccurrenceReference) {
  return kind === 'exception' || kind === 'ofTheRule';
}

/** The editor open on an existing Event. */
type Editing = Extract<Open, { kind: 'editing' }>;

/**
 * Whether the core refused a change with `error` as a Stale Edit: its Event
 * changed or was deleted since the read, or went with its Calendar, which
 * the core answers with `eventNotFound`.
 */
function isStale(error: unknown) {
  return isErrorCode(error, 'changedSinceRead') || isErrorCode(error, 'eventNotFound');
}

/**
 * The open question which Occurrences of a Recurring Event a change
 * changes, over the editor or, for a drop, the grid (Scope Prompt, new
 * term). It is asked once the core has counted the Exceptions it offers to
 * change too; until then it has no `counts`.
 */
interface ScopePrompt {
  change: ScopeChange;
  counts?: ExceptionCounts;
}

/**
 * The message at the bottom of the window, with its action, such as Undo,
 * if it has one. A confirmation goes after a while; a toast reporting a
 * problem `stays` until dismissed.
 */
interface Toast {
  message: string;
  action?: { label: string; run: () => void };
  stays: boolean;
}

/**
 * What is open over the calendar grid, one at a time, and the steps between
 * them: an Event's details and editor, the Scope Prompt, import from asking for
 * the file to its outcome, sending what a paused Calendar holds back, notices,
 * settings and About, with the message at the bottom of the window and the
 * modal "Working…". It writes through the core and tells the Window Model which
 * Event's details are open and which read the editor started from; the Window
 * Model never knows about it. Read its fields as `dialogs.x`; destructuring
 * them loses their reactivity.
 */
export class WindowDialogs {
  readonly #core: CoreApi;
  readonly #model: WindowModel;

  #open = $state<Open>();
  #scopePrompt = $state<ScopePrompt>();
  /** Answers the Scope Prompt while it is open. */
  #chooseScope: ((choice: ScopeChoice | null) => void) | undefined;
  /** Why an action in the open details or About dialog failed. */
  #failure = $state<string>();
  #rescheduleFailure = $state<string>();
  #toast = $state<Toast>();
  /** Counts editor sessions, so that each one starts from its own draft. */
  #editorSession = $state(0);
  /** The app's name, FreeCal or FreeCal Dev, read when About first opens. */
  #appName = $state<string>();
  /** FreeCal's version, read when About first opens. */
  #version = $state<string>();
  /** Why the last import from the open import dialog failed. */
  #importFailure = $state<string>();
  /** What the modal "Working…" dialog says while a long command runs. */
  #working = $state<string>();
  /**
   * The Calendars whose Unsent Changes still wait after quitting tried to
   * send them, while the quit dialog asks whether to quit anyway.
   */
  #quitting = $state<UnsentAtQuit[]>();
  /** Why quitting failed, or why the tray's Quit or closing the window may not quit, if so. */
  #quitFailure = $state<string>();
  /** The last Undo or redo asked for, which the next one waits for. */
  #taking: Promise<void> = Promise.resolve();

  /** The Calendars new, edited and imported Events can go into: those that aren't Read-only. */
  readonly #writableCalendars: Calendar[];

  constructor(core: CoreApi, model: WindowModel) {
    this.#core = core;
    this.#model = model;
    this.#writableCalendars = $derived(
      model.directory?.calendars.filter((calendar) => canEdit(calendar, false)) ?? [],
    );
  }

  /** What is open over the grid, apart from the Scope Prompt. */
  get open() {
    return this.#open;
  }
  /**
   * Whether anything is open over the grid, the Scope Prompt, "Working…"
   * and the quit dialog too.
   */
  get isOpen() {
    return (
      this.#open !== undefined ||
      this.#scopePrompt !== undefined ||
      this.#working !== undefined ||
      this.#quitting !== undefined
    );
  }
  get scopePrompt() {
    return this.#scopePrompt;
  }
  /** Why an action in the open details or About dialog failed. */
  get failure() {
    return this.#failure;
  }
  /**
   * Why the last drag or resize failed, until the next one succeeds or is
   * refused as a Stale Edit, which the toast says.
   */
  get rescheduleFailure() {
    return this.#rescheduleFailure;
  }
  get toast() {
    return this.#toast;
  }
  /** Changes with each editor opened, so that each one starts from its own draft. */
  get editorSession() {
    return this.#editorSession;
  }
  get appName() {
    return this.#appName;
  }
  get version() {
    return this.#version;
  }
  /** Why the last import from the open import dialog failed. */
  get importFailure() {
    return this.#importFailure;
  }
  /** What the modal "Working…" dialog says while a long command runs. */
  get working() {
    return this.#working;
  }
  /** The Calendars the quit dialog lists, while it is open. */
  get quitting() {
    return this.#quitting;
  }
  /** Why quitting failed, or why the tray's Quit or closing the window may not quit, if so. */
  get quitFailure() {
    return this.#quitFailure;
  }
  /** The Calendars new, edited and imported Events can go into: those that aren't Read-only. */
  get writableCalendars() {
    return this.#writableCalendars;
  }
  /** Why the open editor can't be saved any more, once its Event changed or was deleted. */
  get changedMeanwhile() {
    const open = this.#open;
    if (open?.kind !== 'editing' || !open.changedMeanwhile) return undefined;
    // The title the editor was opened with: the draft it started from.
    return t('event.changedMeanwhile', { title: titleText(open.draft.title) });
  }
  /**
   * What the grid marks, none when neither the details nor the editor are
   * open: the identity of the details read, or of those the editor started
   * from, and the Selection Key until the first read answers. The two differ
   * where the details followed an Exception made, or removed, at the
   * Occurrence since (`Opened::load_details`), so the grid marks what they show.
   */
  get selected() {
    const open = this.#open;
    if (open?.kind === 'editing') return open.reference.identity;
    return this.#details?.reference.identity ?? this.#model.selectionKey;
  }
  /**
   * The details open, as last read, none while they aren't open or not
   * read yet.
   */
  get #details() {
    return this.#open?.kind === 'details' ? this.#model.opened : undefined;
  }
  /**
   * Whether the grid holds back a new today for a dropped Occurrence while
   * the user chooses its recurrence scope, as it does during the drag.
   */
  get dropHeld() {
    return this.#scopePrompt?.change === 'move';
  }

  /** The Calendar new things go into: the first shown writable one. */
  #defaultCalendar(): Calendar | undefined {
    const writable = this.writableCalendars;
    return writable.find((calendar) => calendar.shown) ?? writable[0];
  }

  /** Opens the editor for a new Event, or says where to create a Calendar first. */
  startCreating(shownTimes: ShownTimes) {
    const target = this.#defaultCalendar();
    if (!target) {
      this.#showNotice(
        t('event.noCalendarTitle'),
        t('event.noCalendarBody', { account: t('account.local') }),
      );
      return;
    }
    this.#editorSession++;
    this.#show({
      kind: 'creating',
      draft: {
        calendarId: target.id,
        title: '',
        shownTimes,
        location: '',
        description: '',
        repeat: null,
      },
    });
  }

  /**
   * Opens the details of the Occurrence with the Occurrence Identity
   * `identity`.
   */
  openDetails(identity: OccurrenceIdentity) {
    this.#failure = undefined;
    this.#show({ kind: 'details', deleting: false });
    this.#model.openDetails(identity, () => this.close());
  }

  /**
   * Edits what the open details show; for an Occurrence whose change asks
   * the Scope Prompt, that Occurrence, and Save asks which Occurrences the
   * change is for.
   */
  startEditing() {
    const event = this.#details;
    if (!event) return;
    this.#editorSession++;
    this.#show({
      kind: 'editing',
      draft: {
        calendarId: event.calendarId,
        title: event.title,
        shownTimes: event.shownTimes,
        location: event.location.text,
        description: event.description.text,
        repeat: event.repeat,
      },
      customRepeat: event.customRepeat,
      repeatable: event.repeatEditable,
      reference: event.reference,
      changedMeanwhile: false,
    });
    if (this.#open?.kind === 'editing') this.#watch(this.#open);
  }

  /**
   * Saves the open editor's draft and closes the editor, without opening
   * the details again: the grid shows the change. Where the change asks the
   * Scope Prompt (`asksScope`) it asks which Occurrences the change is for
   * first, and cancelling that leaves the editor open; one of the kind
   * single is changed alone. A Stale Edit leaves the editor open and says so
   * (`changedMeanwhile`); for any other failure it rejects, for the editor
   * to say why. Where the user closed the editor while the change was
   * written, the toast says why it failed.
   */
  async save(draft: EventDraft) {
    const editor = this.#open;
    if (editor?.kind === 'creating') {
      try {
        await this.#core.createEvent(draft);
      } catch (error) {
        if (this.#open === editor) throw error;
        this.#showSaveFailure(error);
        return;
      }
      this.#closeIfOpen(editor);
      this.#confirm(t('undo.done.created'));
      return;
    }
    if (editor?.kind !== 'editing') return;
    const { reference } = editor;
    try {
      // The answers are dropped: the editor closes, and nothing stays open to
      // follow the Event. The watch ends before each write, as the change
      // saved would make the editor's own read stale.
      if (!asksScope(reference)) {
        this.#model.unwatchRead();
        await this.#core.editEvent(reference, draft);
      } else {
        const change = sameRepeat(draft.repeat, editor.draft.repeat) ? 'edit' : 'editRepeat';
        const choice = await this.#askScope(change, () =>
          this.#core.exceptionCounts(reference, draft),
        );
        // Changed while the Exceptions were counted, the Scope Prompt may not
        // have asked at all.
        if (choice === null || editor.changedMeanwhile) return;
        this.#model.unwatchRead();
        await this.#core.editOccurrence(reference, choice, draft);
      }
    } catch (error) {
      if (this.#open !== editor) {
        if (isStale(error)) this.#askToTryAgain(editor.draft.title);
        else this.#showSaveFailure(error);
        return;
      }
      if (isStale(error)) {
        this.#becameStale(editor);
        return;
      }
      this.#watch(editor);
      throw error;
    }
    this.#closeIfOpen(editor);
    this.#confirm(t('undo.done.edited'));
  }

  /** The toast says why a Save failed whose editor the user closed meanwhile. */
  #showSaveFailure(error: unknown) {
    this.#showProblem(t('event.saveFailed', { error: errorText(error) }));
  }

  /** Watches the read `editor` started from, to say at once when its Event changes. */
  #watch(editor: Editing) {
    this.#model.watchRead(editor.reference, () => this.#becameStale(editor));
  }

  /**
   * The Event of the open `editor` changed or was deleted since its read:
   * the editor says so from now on, and a Scope Prompt open over it closes.
   */
  #becameStale(editor: Editing) {
    this.#model.unwatchRead();
    editor.changedMeanwhile = true;
    this.chooseScope(null);
  }

  /** Leaves the editor: back to the details of an existing Event, else closed. */
  cancelEditing() {
    const { selectionKey } = this.#model;
    if (this.#open?.kind === 'editing' && selectionKey) this.openDetails(selectionKey);
    else this.close();
  }

  /** The user chose in the Scope Prompt, or cancelled it with `null`. */
  chooseScope(choice: ScopeChoice | null) {
    this.#chooseScope?.(choice);
  }

  /**
   * A drag or resize in the grid of the Occurrence with the Occurrence
   * Reference `reference` and the title `title`, as the grid read it; where
   * the change asks the Scope Prompt (`asksScope`), it asks which
   * Occurrences move first. Rejects when a dialog is open, as when a
   * shortcut opened one during the drag, when the user cancels or when the
   * core fails, and the grid puts the Occurrence back.
   */
  async reschedule(reference: OccurrenceReference, title: string, shownTimes: ShownTimes) {
    // Every dialog is modal, so only a drag under way when one opened drops here.
    if (this.isOpen) throw new Error('A dialog opened during the move.');
    let write: () => Promise<unknown>;
    if (!asksScope(reference)) {
      // What moves here is a single Event, which changes alone.
      write = () => this.#core.rescheduleEvent(reference, shownTimes);
    } else {
      // The counts fail as the move does, as when the Occurrence changed
      // since the grid read it.
      const choice = await this.#askScope('move', () =>
        this.#core.rescheduleExceptionCounts(reference, shownTimes),
      ).catch((error: unknown) => this.#moveFailed(error, title));
      if (choice === null) throw new Error('The move was cancelled.');
      write = () => this.#core.rescheduleOccurrence(reference, choice, shownTimes);
    }
    try {
      await write();
      this.#rescheduleFailure = undefined;
      this.#confirm(t('undo.done.rescheduled'));
    } catch (error) {
      this.#moveFailed(error, title);
    }
  }

  /** Says why a move of the Event titled `title` failed, and rejects with `error`. */
  #moveFailed(error: unknown, title: string): never {
    if (isStale(error)) {
      this.#rescheduleFailure = undefined;
      this.#askToTryAgain(title);
    } else this.#rescheduleFailure = t('event.rescheduleFailed', { error: errorText(error) });
    throw error;
  }

  /** The toast says that the Event titled `title` changed before the user's change to it. */
  #askToTryAgain(title: string) {
    this.#showProblem(t('event.changedMeanwhileTryAgain', { title: titleText(title) }));
  }

  /**
   * A drag the grid refused, because the Calendar of the Occurrence `dragged`
   * is read-only or its Event has guests, as `whyReadOnly` says.
   */
  refuseDrag(dragged: Occurrence) {
    const calendar = this.#model.directory?.calendars.find(
      (found) => found.id === dragged.calendarId,
    );
    if (!calendar) return;
    const title = titleText(dragged.title);
    const why = whyReadOnly(calendar, dragged.hasGuests);
    if (why === 'calendarReadOnly') {
      this.#showProblem(t('event.readOnlyDrag', { title, calendar: calendar.name }));
    } else if (why === 'eventHasGuests') {
      this.#showProblem(t('event.hasGuestsDrag', { title }));
    }
  }

  /** Deletes the Event whose details are open, all its Occurrences. */
  async remove() {
    await this.#deleting((reference) => this.#core.deleteEvent(reference));
  }

  /** Deletes the Occurrence whose details are open, where its change asks the Scope Prompt. */
  async removeOccurrence() {
    const details = this.#details;
    if (!details || !asksScope(details.reference)) return;
    await this.#deleting((reference) => this.#core.deleteOccurrence(reference));
  }

  /** Opens a link of the open details or About in the system browser. */
  async openLink(url: string) {
    try {
      await this.#core.openLink(url);
    } catch (error) {
      this.#failure = t('link.openFailed', { error: errorText(error) });
    }
  }

  openSettings() {
    this.#model.forgetSettingsFailure();
    this.#show({ kind: 'settings' });
  }

  openAbout() {
    this.#failure = undefined;
    this.#show({ kind: 'about' });
    // Without the name or the version About still says everything else.
    if (this.#appName === undefined)
      this.#core
        .appName()
        .then(
          (read) => (this.#appName = read),
          logFailure(this.#core, 'Reading the app’s name for About failed'),
        );
    if (this.#version === undefined)
      this.#core
        .version()
        .then(
          (read) => (this.#version = read),
          logFailure(this.#core, 'Reading FreeCal’s version for About failed'),
        );
  }

  /** Asks for a file to import, then opens the import dialog for it. */
  async startImport() {
    if (!this.#defaultCalendar()) {
      this.#showNotice(
        t('import.noCalendarTitle'),
        t('event.noCalendarBody', { account: t('account.local') }),
      );
      return;
    }
    let file: string | null;
    try {
      file = await this.#core.pickImportFile(t('import.fileDialogTitle'), t('import.fileFilter'));
    } catch (error) {
      this.#showNotice(
        t('import.pickFailedTitle'),
        t('import.pickFailed', { error: errorText(error) }),
      );
      return;
    }
    if (file === null) return;
    const target = this.#defaultCalendar();
    // The user may have opened something else while the file dialog was showing.
    if (!target || this.isOpen) {
      this.#discardImport();
      return;
    }
    this.#importFailure = undefined;
    this.#show({ kind: 'importing', file, calendarId: target.id });
  }

  /** Closes the import dialog and lets its file go, unless its import runs. */
  cancelImport() {
    // Nothing closes the dialog while its import runs, not even an Escape
    // that reaches it under "Working…".
    if (this.#working) return;
    this.#discardImport();
    if (this.#open?.kind === 'importing') this.close();
  }

  /**
   * Imports the open import dialog's file into `calendarId`, saying
   * "Working…" meanwhile; once done, the toast says what changed, how many
   * events changed on their own it removed and how many it left out, where
   * there are any. A failure stays in the dialog.
   */
  async runImport(calendarId: CalendarId, existing: ExistingEvents) {
    if (this.#open?.kind !== 'importing') return;
    const { file } = this.#open;
    try {
      const outcome = await this.#whileWorking(t('working.importing', { file }), () =>
        this.#core.runImport(calendarId, existing),
      );
      this.close();
      const done = t('import.done', {
        file,
        imported: String(outcome.imported),
        updated: String(outcome.updated),
        skipped: String(outcome.skipped),
      });
      const removed = outcome.removed > 0 ? [tCount('import.removed', outcome.removed)] : [];
      const leftOut = outcome.leftOut > 0 ? [tCount('import.leftOut', outcome.leftOut)] : [];
      this.#confirm([done, ...removed, ...leftOut].join(' '));
    } catch (error) {
      this.#importFailure = t('import.failed', { error: errorText(error) });
    }
  }

  dismissToast() {
    this.#toast = undefined;
  }

  /**
   * Ctrl+Z (ADR 0027): takes back the newest of the user's own changes and
   * redos not taken back yet, after the Undo or redo running, if any. The
   * toast says what it undid and offers "Redo", or stays and says what blocks
   * it. While a dialog is open, a Ctrl+Z waiting does nothing.
   */
  undo() {
    return this.#take(() => this.#core.ctrlZ(), false);
  }

  /** Ctrl+Shift+Z: takes back the newest Undo not taken back yet, as `undo` does, without "Redo". */
  redo() {
    return this.#take(() => this.#core.redo(), true);
  }

  /**
   * Quit, from the main menu, the tray or the window's close (spec:
   * "Quitting").
   * With Unsent Changes waiting, it first tries to send them for a few
   * seconds under "Working…", and quits if that sent them all; otherwise
   * the quit dialog asks, listing the Calendars whose changes still wait
   * and why. What is open over the grid stays open beneath. A Quit while
   * one runs or asks does nothing.
   */
  async quit() {
    if (this.#working !== undefined || this.#quitting !== undefined) return;
    // Read now, as the window's may lag behind a change just made; should
    // the read fail, the window's are the answer.
    const before = await this.#core.syncStatuses().catch(() => this.#model.syncStatuses);
    if (!before || unsentCount(before) === 0) return this.quitAnyway();
    const after = await this.#whileWorking(tCount('working.sending', unsentCount(before)), () =>
      // What waited before still waits, as far as the window knows: the quit
      // dialog shows it as unsent.
      this.#core.sendBeforeQuit().catch(() => before),
    );
    const unsent = unsentAtQuit(after, this.#model.directory?.calendars ?? []);
    if (unsent.length === 0) return this.quitAnyway();
    this.#quitting = unsent;
  }

  /**
   * Follows the tray's Quit and the window's close, which quit as Quit in
   * the main menu does while Unsent Changes wait; returns how to stop.
   * Should the window fail to follow them, they may do nothing, so the
   * window says so (ADR 0021, case 1).
   */
  followQuitAsked(): () => void {
    const stopping = this.#core.onQuitAsked(() => void this.quit());
    stopping.catch(
      (error) => (this.#quitFailure = t('app.closeNotFollowed', { error: errorText(error) })),
    );
    // Nothing to stop where following failed.
    return () =>
      void stopping.then(
        (stop) => stop(),
        () => {},
      );
  }

  /** Closes the quit dialog without quitting. */
  cancelQuit() {
    this.#quitting = undefined;
  }

  /** Quits at once, leaving any Unsent Changes for the next start. */
  quitAnyway() {
    this.#quitting = undefined;
    this.#quitFailure = undefined;
    this.#core
      .quit()
      .catch((error) => (this.#quitFailure = t('app.quitFailed', { error: errorText(error) })));
  }

  /** Opens the dialog of the paused Calendar `calendar`, unless it is no longer paused. */
  reviewPaused(calendar: Calendar) {
    this.#reviewPaused(calendar, false);
  }

  /** {@link reviewPaused}, `nothingSent` after a "Send" that sent nothing. */
  #reviewPaused(calendar: Calendar, nothingSent: boolean) {
    const changes = this.#model.heldBackIn(calendar.id);
    if (changes) this.#show({ kind: 'reviewingPaused', calendar, changes, nothingSent });
  }

  /**
   * "Send" in the dialog of a paused Calendar, for the numbers `shown` there:
   * closes it and sends what the Calendar holds back. Where that is more by
   * then, nothing was sent, and the dialog opens again, saying so, with the
   * new numbers, unless something else is open, the quit dialog too: the pause
   * mark has them as well. A refusal, the Calendar being no longer paused,
   * only reads the Sync Status again; any other failure the toast says too, as
   * one that kept the sync from starting is in no Sync Status (ADR 0021).
   */
  async sendPaused(shown: ChangesToServer) {
    const open = this.#open;
    if (open?.kind !== 'reviewingPaused') return;
    this.close();
    try {
      const heldBack = await this.#core.sendPaused(open.calendar.id, shown);
      if (!heldBack) return;
      await this.#model.rereadSyncStatuses();
      if (!this.isOpen) this.#reviewPaused(open.calendar, true);
    } catch (error) {
      if (!isErrorCode(error, 'calendarNotPaused')) {
        this.#showProblem(t('paused.sendFailed', { error: errorText(error) }));
      }
      await this.#model.rereadSyncStatuses();
    }
  }

  /** Closes what is open over the grid. */
  close() {
    this.#show(undefined);
    this.#failure = undefined;
  }

  /** Closes `open` once its change is written, unless something else is open by then. */
  #closeIfOpen(open: Open) {
    if (this.#open === open) this.close();
  }

  #showNotice(title: string, body: string) {
    this.#show({ kind: 'notice', title, body });
  }

  #discardImport() {
    // Held still, the file is let go of by the next import's.
    this.#core
      .discardImport()
      .catch(logFailure(this.#core, 'Letting go of the file picked to import failed'));
  }

  /** After the user's change, the toast says `message`, with `action` if given. */
  #confirm(message: string, action?: Toast['action']) {
    this.#toast = { message, action, stays: false };
  }

  /** The toast says the problem `message`, and stays until dismissed. */
  #showProblem(message: string) {
    this.#toast = { message, stays: true };
  }

  /**
   * Runs the Undo, or redo where `redo`, that `run` asks the core for once
   * the one before has settled, and shows its reply; nothing if a dialog is
   * open by then.
   */
  #take(run: () => Promise<UndoReply>, redo: boolean): Promise<void> {
    // The chain never rejects: a failure of the core is shown as a toast
    // that stays, and showing the reply runs after, outside the `try`, so
    // that an Undo done is never called failed.
    this.#taking = this.#taking.then(async () => {
      if (this.isOpen) return;
      let reply: UndoReply;
      try {
        reply = await run();
      } catch (error) {
        this.#showProblem(
          t(redo ? 'undo.redoFailed' : 'undo.undoFailed', { error: errorText(error) }),
        );
        return;
      }
      this.#showReply(reply, redo);
    });
    return this.#taking;
  }

  /** Shows `reply`, to an Undo or a redo where `redo`, as a toast. */
  #showReply(reply: UndoReply, redo: boolean) {
    switch (reply.kind) {
      case 'nothingToTakeBack':
        this.#confirm(t(redo ? 'undo.nothingToRedo' : 'undo.nothingToUndo'));
        return;
      case 'blocked':
        this.#showProblem(blockedText(reply.reason, redo));
        return;
      case 'undone': {
        // Before the Directory is first read no Calendar is shown, so none
        // can be undone; the texts name an unknown Calendar as such.
        const directory = this.#model.directory ?? { accounts: [], calendars: [] };
        // The next change's or Undo's toast replaces this one, so the newest
        // Undo is the one it names; but where its Calendar is marked
        // read-only meanwhile, `redo` passes over it to an older one, and
        // its toast says which. `redo` shows every failure as a toast, and
        // its promise never rejects.
        const again = { label: t('undo.redo'), run: () => void this.redo() };
        this.#confirm(undoneText(reply, redo, directory, new Date()), redo ? undefined : again);
      }
    }
  }

  /** Runs `run`, saying `message` under "Working…" until it settles. */
  async #whileWorking<T>(message: string, run: () => Promise<T>): Promise<T> {
    this.#working = message;
    try {
      return await run();
    } finally {
      this.#working = undefined;
    }
  }

  /** Opens `next` over the grid in place of what was open, or nothing. */
  #show(next: Open | undefined) {
    // The Window Model reads the open details only while they are open, and
    // keeps the Selection Key while the details or the editor are.
    if (this.#open?.kind === 'details') this.#model.closeDetails();
    if (this.#open?.kind === 'editing') this.#model.unwatchRead();
    if (next?.kind !== 'details' && next?.kind !== 'editing') this.#model.select(undefined);
    this.#open = next;
  }

  /**
   * Deletes with `write` what the open details show, by its Occurrence
   * Reference, then closes them. A Stale Edit closes them too, as the toast
   * that says so can't be reached beneath them. What the user opened
   * meanwhile stays open.
   */
  async #deleting(write: (reference: OccurrenceReference) => Promise<void>) {
    const open = this.#open;
    const details = this.#details;
    // A second delete would be refused as a Stale Edit, for the user's own first.
    if (!details || open?.kind !== 'details' || open.deleting) return;
    // Taken before the write, during which a Signal may read the details again.
    const { reference, title } = details;
    open.deleting = true;
    try {
      await write(reference);
      this.#closeIfOpen(open);
      this.#confirm(t('undo.done.deleted'));
    } catch (error) {
      open.deleting = false;
      if (isStale(error)) {
        this.#closeIfOpen(open);
        this.#askToTryAgain(title);
        return;
      }
      const message = t('event.deleteFailed', { error: errorText(error) });
      if (this.#open === open) this.#failure = message;
      else this.#showProblem(message);
    }
  }

  /**
   * Asks which Occurrences of a Recurring Event a change to one of them
   * changes, and what becomes of the Exceptions with values of their own, as
   * `counted` counts them for the change. Without counts the change can only
   * be to the Occurrence alone, and nothing is asked. Resolves to `null`
   * when the user cancels. A drop's prompt holds back a "Date changed" while
   * it is open.
   */
  async #askScope(
    change: ScopeChange,
    counted: () => Promise<ExceptionCounts | null>,
  ): Promise<ScopeChoice | null> {
    // Open while the counts load too, so that a drop is held from the start.
    this.#scopePrompt = { change };
    // Answered already while the counts load, it closes once they are there.
    const answer = new Promise<ScopeChoice | null>((choose) => (this.#chooseScope = choose));
    const release = change === 'move' ? this.#model.hold() : undefined;
    try {
      const counts = await counted();
      if (counts === null) return { scope: 'this' };
      this.#scopePrompt = { change, counts };
      return await answer;
    } finally {
      this.#chooseScope = undefined;
      this.#scopePrompt = undefined;
      release?.();
    }
  }
}
