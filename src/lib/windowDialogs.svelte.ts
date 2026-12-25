import type { CoreApi } from '../core/CoreApi';
import type {
  AsksFirst,
  Calendar,
  CalendarId,
  EventDraft,
  EventFingerprint,
  ExceptionCounts,
  LaterChange,
  LeftOut,
  ScopeChoice,
  ExistingEvents,
  OccurrenceIdentity,
  OccurrenceReference,
  ShownTimes,
  UndoAnswer,
  UndoReply,
} from '../core/types';
import { errorText, t, tCount, titleText } from '../i18n';
import { logFailure } from './logFailure';
import { opensWhole, sameIdentity } from './occurrenceIdentity';
import { sameRepeat } from './repeat';
import type { ScopeChange } from './ScopeDialog.svelte';
import { undoneText } from './undoTexts';
import { unsentAtQuit, unsentCount, type UnsentAtQuit } from './unsent';
import { canEdit, whyReadOnly, type WindowModel } from './windowModel.svelte';

/**
 * What is open over the grid, if anything. `details` and `editing` are
 * open on the Window Model's Selection Key, which the details are read by;
 * the grid marks `WindowDialogs.selected`.
 */
type Open =
  | { kind: 'details' }
  | {
      kind: 'editing';
      draft: EventDraft;
      customRepeat: boolean;
      repeatable: boolean;
      /**
       * The Occurrence Reference of the details the editor started from,
       * one read, which Save changes by and whose Event Kind says whether
       * it asks the Scope Prompt.
       */
      reference: OccurrenceReference;
      /**
       * For an identity without a recurrence ID (an Event opened whole, or
       * an Exception), the Event Fingerprint of the same read, which Save
       * hands back so that the core refuses a change to a Recurring Event
       * opened whole where one of its Exceptions changed since; null for an
       * Occurrence of the rule, which hands back the counts' instead.
       */
      fingerprint: EventFingerprint | null;
    }
  | { kind: 'creating'; draft: EventDraft }
  | { kind: 'importing'; file: string; calendarId: CalendarId }
  | { kind: 'notice'; title: string; body: string }
  /** The dialog asking first about the Events an Undo, or a redo where `redo`, leaves out. */
  | { kind: 'asksFirst'; asking: AsksFirst; redo: boolean }
  | { kind: 'settings' }
  | { kind: 'about' };

/**
 * Whether a change to the Occurrence with the Occurrence Reference
 * `reference` asks the Scope Prompt: an Exception's, wherever it was
 * opened, and an Occurrence of a Recurring Event's rule; a single Event's
 * and a Recurring Event's opened whole, by its ID alone, ask none.
 */
function asksScope({ identity, kind }: OccurrenceReference) {
  return kind === 'exception' || (kind === 'recurringEvent' && !opensWhole(identity));
}

/** Whether `open` is open on the Window Model's Selection Key: the details or the editor. */
function isOnSelection(open: Open | undefined) {
  return open?.kind === 'details' || open?.kind === 'editing';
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
 * them: an Event's details and editor, the Scope Prompt,
 * import from asking for the file to its outcome, notices, settings and About,
 * with the message at the bottom of the window and the modal "Working…".
 * It writes through the core and tells the Window Model which Event's
 * details are open; the Window Model never knows about it. Read its fields
 * as `dialogs.x`; destructuring them loses their reactivity.
 */
export class WindowDialogs {
  readonly #core: CoreApi;
  readonly #model: WindowModel;

  #open = $state<Open>();
  #scopePrompt = $state<ScopePrompt>();
  /** Answers the Scope Prompt once its counts are there. */
  #chooseScope: ((choice: ScopeChoice | null) => void) | undefined;
  /** Why an action in the open details or About dialog failed. */
  #failure = $state<string>();
  #rescheduleFailure = $state<string>();
  #toast = $state<Toast>();
  /** Counts editor sessions, so that each one starts from its own draft. */
  #editorSession = $state(0);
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
  /** Why quitting failed, or why closing the window may not quit, if so. */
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
  /** Why the last drag or resize failed, until one succeeds. */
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
  /** Why quitting failed, or why closing the window may not quit, if so. */
  get quitFailure() {
    return this.#quitFailure;
  }
  /** The Calendars new, edited and imported Events can go into: those that aren't Read-only. */
  get writableCalendars() {
    return this.#writableCalendars;
  }
  /** What the details or the editor are open on, the Window Model's Selection Key. */
  get #selectionKey() {
    return isOnSelection(this.#open) ? this.#model.selectionKey : undefined;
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
    return this.#details?.reference.identity ?? this.#selectionKey;
  }
  /**
   * The details open, as last read, none while they aren't open or not
   * read yet.
   */
  get #details() {
    return this.#open?.kind === 'details' ? this.#model.opened : undefined;
  }
  /**
   * Whether the open details are of an Occurrence whose change asks the
   * Scope Prompt, so that Delete offers it alone.
   */
  get occurrenceOpen() {
    const details = this.#details;
    return details !== undefined && asksScope(details.reference);
  }
  /** The Occurrence in view with the Occurrence Identity `identity`. */
  #occurrence(identity: OccurrenceIdentity) {
    return this.#model.occurrences.find((occurrence) =>
      sameIdentity(occurrence.reference.identity, identity),
    );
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
   * `identity`, or, by an Event's ID alone, of that Event whole.
   */
  openDetails(identity: OccurrenceIdentity) {
    this.#failure = undefined;
    this.#show({ kind: 'details' });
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
      fingerprint: event.fingerprint,
    });
  }

  /**
   * Saves the open editor's draft and closes the editor, without opening
   * the details again: the grid shows the change. Where the change asks the
   * Scope Prompt (`asksScope`) it asks which Occurrences the change is for
   * first, and cancelling that leaves the editor open; any other Event is
   * changed whole. Rejects when the core does, for the editor to say why.
   */
  async save(draft: EventDraft) {
    const editor = this.#open;
    if (editor?.kind === 'creating') {
      await this.#core.createEvent(draft);
      this.close();
      this.#confirm(t('undo.done.created'));
      return;
    }
    if (editor?.kind !== 'editing') return;
    const { reference, fingerprint } = editor;
    // The answer is dropped: the editor closes, and nothing stays open to
    // follow the Event. The Field Groups a Stale Edit was combined with go
    // to the toast of ticket 291.
    if (!asksScope(reference)) {
      // A Stale Edit is combined where it can be; asking about one the core
      // refuses is ticket 291's: until then the refusal is shown.
      await this.#core.editEvent(reference, fingerprint, 'refuse', draft);
    } else {
      const change = sameRepeat(draft.repeat, editor.draft.repeat) ? 'edit' : 'editRepeat';
      const choice = await this.#askScope(change, () =>
        this.#core.exceptionCounts(reference, draft),
      );
      if (choice === null) return;
      await this.#core.editOccurrence(reference, choice, draft);
    }
    this.close();
    this.#confirm(t('undo.done.edited'));
  }

  /** Leaves the editor: back to the details of an existing Event, else closed. */
  cancelEditing() {
    const selectionKey = this.#selectionKey;
    if (this.#open?.kind === 'editing' && selectionKey) this.openDetails(selectionKey);
    else this.close();
  }

  /** The user chose in the Scope Prompt, or cancelled it with `null`. */
  chooseScope(choice: ScopeChoice | null) {
    this.#chooseScope?.(choice);
  }

  /**
   * A drag or resize in the grid of the Occurrence with the Occurrence
   * Reference `reference`, as the grid read it; where the change asks
   * the Scope Prompt (`asksScope`), it asks which Occurrences move first. Rejects when a dialog is open, as
   * when a shortcut opened one during the drag, when the user cancels or
   * when the core fails, and the grid puts the Occurrence back.
   */
  async reschedule(reference: OccurrenceReference, shownTimes: ShownTimes) {
    // Every dialog is modal, so only a drag under way when one opened drops here.
    if (this.isOpen) throw new Error('A dialog opened during the move.');
    let write: () => Promise<unknown>;
    if (!asksScope(reference)) {
      // A grid Occurrence carries no Event Fingerprint, and what moves here,
      // a single Event or an Exception that changes alone, needs none.
      write = () => this.#core.rescheduleEvent(reference, null, 'refuse', shownTimes);
    } else {
      // The counts fail as the move does, as when the Occurrence changed
      // since the grid read it.
      const choice = await this.#askScope('move', () =>
        this.#core.rescheduleExceptionCounts(reference, shownTimes),
      ).catch((error: unknown) => this.#moveFailed(error));
      if (choice === null) throw new Error('The move was cancelled.');
      write = () => this.#core.rescheduleOccurrence(reference, choice, shownTimes);
    }
    try {
      await write();
      this.#rescheduleFailure = undefined;
      this.#confirm(t('undo.done.rescheduled'));
    } catch (error) {
      this.#moveFailed(error);
    }
  }

  /** Says why a move failed, and rejects with `error`. */
  #moveFailed(error: unknown): never {
    this.#rescheduleFailure = t('event.rescheduleFailed', { error: errorText(error) });
    throw error;
  }

  /**
   * A drag the grid refused, because the Occurrence's Calendar is read-only
   * or its Event has guests, as `whyReadOnly` says: of the Occurrence with
   * the Occurrence Identity `identity`.
   */
  refuseDrag(identity: OccurrenceIdentity) {
    const dragged = this.#occurrence(identity);
    const calendar = this.#model.directory?.calendars.find(
      (found) => found.id === dragged?.calendarId,
    );
    if (!dragged || !calendar) return;
    const title = titleText(dragged.title);
    const why = whyReadOnly(calendar, dragged.hasGuests);
    if (why === 'calendarReadOnly') {
      this.#toast = {
        message: t('event.readOnlyDrag', { title, calendar: calendar.name }),
        stays: true,
      };
    } else if (why === 'eventHasGuests') {
      this.#toast = { message: t('event.hasGuestsDrag', { title }), stays: true };
    }
  }

  /** Deletes the Event whose details are open, all its Occurrences. */
  async remove() {
    const details = this.#details;
    if (!details) return;
    const { reference } = details;
    await this.#deleting(() => this.#core.deleteEvent(reference));
  }

  /** Deletes the Occurrence whose details are open, where its change asks the Scope Prompt. */
  async removeOccurrence() {
    const details = this.#details;
    if (!details || !asksScope(details.reference)) return;
    const { reference } = details;
    await this.#deleting(() => this.#core.deleteOccurrence(reference));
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
    // Without the version About still says everything else.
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
   * there are any. A
   * failure stays in the dialog.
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
   * Ctrl+Z (ADR 0020): takes back the user's newest own change in effect,
   * after the Undo or redo running, if any; the toast says what it undid
   * and offers "Redo", or the dialog asks first. While that dialog is open,
   * a Ctrl+Z waiting does nothing.
   */
  undo() {
    return this.#take(() => this.#core.ctrlZ(), { redo: false, unlessOpen: true });
  }

  /** Ctrl+Shift+Z: takes back the newest Undo in effect, as `undo` does, without "Redo". */
  redo() {
    return this.#take(() => this.#core.redo(), { redo: true, unlessOpen: true });
  }

  /** Answers the open dialog asking first, taking back as `answer` says. */
  answerAsksFirst(answer: UndoAnswer) {
    if (this.#open?.kind !== 'asksFirst') return Promise.resolve();
    const { asking, redo } = this.#open;
    this.close();
    return this.#take(() => this.#core.undoSnapshot(asking.takenBack, asking.uid, answer), {
      redo,
    });
  }

  /**
   * "Restore my version" of `leftOut`, from the dialog asking first: the
   * Undo of the Incoming Sync Snapshot of `replacement`, limited to its UID.
   */
  restoreMyVersion(leftOut: LeftOut, replacement: LaterChange) {
    this.close();
    return this.#take(() => this.#core.undoSnapshot(replacement.snapshot, leftOut.uid, null), {
      redo: false,
    });
  }

  /**
   * Quit, from the main menu or the window's close (spec: "Quitting").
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
   * Follows the window's close, which quits as Quit does while Unsent
   * Changes wait; returns how to stop. Should the window fail to follow it,
   * the close may do nothing, so the window says so (ADR 0021, case 1).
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

  /** Closes what is open over the grid. */
  close() {
    this.#show(undefined);
    this.#failure = undefined;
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

  /** After the user's change, the toast says `message`. */
  #confirm(message: string) {
    this.#toast = { message, stays: false };
  }

  /**
   * Runs the Undo, or redo where `redo`, that `run` asks the core for once
   * the one before has settled, and shows its reply; where `unlessOpen`,
   * nothing if a dialog is open by then.
   */
  #take(
    run: () => Promise<UndoReply | null>,
    { redo, unlessOpen = false }: { redo: boolean; unlessOpen?: boolean },
  ): Promise<void> {
    // The chain never rejects: a failure of the core is shown as a toast
    // that stays, and showing the reply runs after, outside the `try`, so
    // that an Undo done is never called failed.
    this.#taking = this.#taking.then(async () => {
      if (unlessOpen && this.isOpen) return;
      let reply: UndoReply | null;
      try {
        reply = await run();
      } catch (error) {
        const message = t(redo ? 'undo.redoFailed' : 'undo.undoFailed', {
          error: errorText(error),
        });
        this.#toast = { message, stays: true };
        return;
      }
      this.#showReply(reply, redo);
    });
    return this.#taking;
  }

  /** Shows `reply`, to an Undo or a redo where `redo`: the toast, or the dialog asking first. */
  #showReply(reply: UndoReply | null, redo: boolean) {
    if (reply === null) {
      this.#confirm(t(redo ? 'undo.nothingToRedo' : 'undo.nothingToUndo'));
    } else if (reply.kind === 'asksFirst') {
      this.#show({ kind: 'asksFirst', asking: reply, redo });
    } else {
      // Before the Directory is first read no Calendar is shown, so none
      // can be undone; the texts name an unknown Calendar as such.
      const directory = this.#model.directory ?? { accounts: [], calendars: [] };
      const message = undoneText(reply, redo, directory, new Date());
      this.#toast = { message, stays: false };
      // Its redo is the Undo of this Undo: exactly it, while this toast
      // shows, which the next change's or Undo's toast replaces.
      if (!redo) {
        // `#take` shows every failure as a toast, and its promise never rejects.
        const run = () =>
          void this.#take(() => this.#core.undoSnapshot(reply.undo, null, null), {
            redo: true,
            unlessOpen: true,
          });
        this.#toast.action = { label: t('undo.redo'), run };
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
    // The Window Model reads the open details only while they
    // are open, and keeps the Selection Key while the details or the editor are.
    if (this.#open?.kind === 'details') this.#model.closeDetails();
    if (!isOnSelection(next)) this.#model.select(undefined);
    this.#open = next;
  }

  /** Deletes as `write` does the Event whose details are open, then closes them. */
  async #deleting(write: () => Promise<void>) {
    try {
      await write();
      this.close();
      this.#confirm(t('undo.done.deleted'));
    } catch (error) {
      this.#failure = t('event.deleteFailed', { error: errorText(error) });
    }
  }

  /**
   * Asks which Occurrences of a Recurring Event a change to one of them
   * changes, what becomes of the Exceptions with values of their own, as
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
    const release = change === 'move' ? this.#model.hold() : undefined;
    try {
      const counts = await counted();
      if (counts === null) return { scope: 'this' };
      return await new Promise((choose) => {
        this.#chooseScope = choose;
        this.#scopePrompt = { change, counts };
      });
    } finally {
      this.#chooseScope = undefined;
      this.#scopePrompt = undefined;
      release?.();
    }
  }
}
