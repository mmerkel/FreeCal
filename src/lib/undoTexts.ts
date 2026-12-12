/**
 * How the window names an Undo and a redo (ADR 0020): the toast after
 * each, and the dialog asking first with a line for each Event left out.
 * Titles and Calendar names are stored fields, and only ever go into text.
 */
import type {
  Account,
  AsksFirst,
  Calendar,
  CalendarId,
  LaterChange,
  LeftOut,
  SnapshotOrigin,
  Undone,
} from '../core/types';
import { t, tCount } from '../i18n';
import { hourCycle } from './clock.svelte';

/** The Accounts and Calendars the texts name. */
export interface Names {
  accounts: Account[];
  calendars: Calendar[];
}

/** Whether `origin` is a change on the server: an Incoming Sync's, a First Sync's too. */
const onServer = (origin: SnapshotOrigin) =>
  origin.kind === 'incomingSync' || origin.kind === 'firstSync';

/** When a Snapshot was made, the instant `madeAt`: its time on FreeCal's clock, with its date unless it is today, as of `now`. */
export function madeAtText(madeAt: string, now: Date): string {
  const made = new Date(madeAt);
  const today = made.toDateString() === now.toDateString();
  return new Intl.DateTimeFormat(undefined, {
    ...(today ? {} : { dateStyle: 'medium' }),
    timeStyle: 'short',
    hourCycle: hourCycle(),
  }).format(made);
}

/** What the Snapshot of `origin` made at `madeAt` was, whose Events share `title` if any. */
function what(origin: SnapshotOrigin, title: string | null, madeAt: string, now: Date): string {
  const time = madeAtText(madeAt, now);
  switch (origin.kind) {
    case 'userAction':
      return title === null
        ? t('undo.what.change', { time })
        : t(`undo.what.${origin.action}`, { title });
    case 'import':
      return t('undo.what.import', { time });
    case 'undo':
      return title === null ? t('undo.what.undo', { time }) : t('undo.what.titled', { title });
    case 'incomingSync':
    case 'firstSync':
      return t('undo.what.server', { time });
  }
}

const calendarOf = (names: Names, id: CalendarId) =>
  names.calendars.find((calendar) => calendar.id === id);

/** The name of the Calendar `id`, as stored. */
function calendarName(names: Names, id: CalendarId): string {
  return calendarOf(names, id)?.name ?? t('undo.unknownCalendar');
}

/** Whether the Calendar `id` belongs to a server Account. */
function hasServer(names: Names, id: CalendarId): boolean {
  const accountId = calendarOf(names, id)?.accountId;
  const account = names.accounts.find((account) => account.id === accountId);
  return account !== undefined && account.provider !== 'local';
}

/**
 * The toast after an Undo, or after a redo where `redo`: what was taken
 * back, and for a change on the server its Calendars, the time, the number
 * of Events and "also on the server" where a Calendar has a server.
 */
export function undoneText(undone: Undone, redo: boolean, names: Names, now: Date): string {
  const parts = [what(undone.origin, undone.title, undone.madeAt, now)];
  // What names its Event by its title needs no count.
  if (undone.title === null || undone.origin.kind === 'import' || onServer(undone.origin)) {
    const events = undone.changed.reduce((sum, changed) => sum + changed.events, 0);
    parts.push(tCount('undo.events', events));
  }
  if (!onServer(undone.origin)) {
    return t(redo ? 'undo.redone' : 'undo.undone', { what: parts.join(', ') });
  }
  if (undone.changed.some((changed) => hasServer(names, changed.calendar))) {
    parts.push(t('undo.alsoOnServer'));
  }
  const calendars = undone.changed
    .map((changed) => t('undo.calendar', { calendar: calendarName(names, changed.calendar) }))
    .join(', ');
  return t(redo ? 'undo.redoneIn' : 'undo.undoneIn', { calendars, what: parts.join(', ') });
}

/** The title of the dialog asking first: the Undo or redo of the Snapshot it names. */
export function askingTitle(asking: AsksFirst, redo: boolean, now: Date): string {
  const named = what(asking.origin, asking.title, asking.madeAt, now);
  return t(redo ? 'undo.ask.redoTitle' : 'undo.ask.undoTitle', { what: named });
}

/** The later change a line of the dialog names: a replacement first, then the server's, then the first. */
function namedLaterChange(laterChanges: LaterChange[]): LaterChange | undefined {
  return (
    laterChanges.find((later) => later.replaced) ??
    laterChanges.find((later) => onServer(later.origin)) ??
    laterChanges[0]
  );
}

/** The Server Event Replacement whose Undo, limited to `leftOut`'s UID, restores the user's version. */
export function replacement(leftOut: LeftOut): LaterChange | undefined {
  if (leftOut.reason.kind !== 'conflict') return undefined;
  return leftOut.reason.later_changes.find((later) => later.replaced);
}

/** The dialog's line for `leftOut`: why it is left out, or for a move's one side what taking it back does. */
export function leftOutText(leftOut: LeftOut, names: Names): string {
  const { title, reason } = leftOut;
  const calendar = calendarName(names, leftOut.calendar);
  switch (reason.kind) {
    case 'readOnly':
      return t('undo.leftOut.readOnly', { title, calendar });
    case 'moveSide': {
      const restores = reason.then === 'restoredInOrigin';
      if (reason.other_side.kind === 'removed') {
        const key = restores ? 'undo.leftOut.removedRestore' : 'undo.leftOut.removedDelete';
        return t(key, { title, calendar });
      }
      const other = calendarName(names, reason.other_side.calendar);
      const key = restores ? 'undo.leftOut.readOnlyRestore' : 'undo.leftOut.readOnlyDelete';
      return t(key, { title, calendar, other });
    }
    case 'conflict': {
      const later = namedLaterChange(reason.later_changes);
      if (later === undefined) return t('undo.leftOut.changed', { title });
      if (later.replaced) return t('undo.leftOut.replaced', { title });
      if (onServer(later.origin)) return t('undo.leftOut.server', { title });
      const action =
        later.origin.kind === 'userAction'
          ? t(`undo.by.${later.origin.action}`)
          : t(`undo.by.${later.origin.kind}`);
      return t('undo.leftOut.own', { title, action });
    }
  }
}
