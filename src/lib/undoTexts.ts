/**
 * How the window names an Undo and a redo (ADR 0027): the toast after
 * each, and the toast saying what blocks one.
 * Titles and Calendar names are stored fields: they go into the texts of
 * `t`, which the window shows as text, as the hostile fixture's tests
 * check (`fixtures/hostile-event.json`).
 */
import type { BlockedReason, CalendarId, NamedChange, SnapshotOrigin, Undone } from '../core/types';
import { t, tCount, titleText } from '../i18n';
import { hourCycle } from './clock.svelte';
import { fromServer, type Directory } from './windowModel.svelte';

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

/** What the change `{ origin, madeAt }` was, whose Events share `title` if any. */
function changeText({ origin, madeAt }: NamedChange, shared: string | null, now: Date): string {
  const time = madeAtText(madeAt, now);
  const title = shared === null ? null : titleText(shared);
  switch (origin.kind) {
    case 'userAction':
      return title === null
        ? t('undo.what.change', { time })
        : t(`undo.what.${origin.action}`, { title });
    case 'import':
      return t('undo.what.import', { time });
    case 'undo':
      return title === null ? t('undo.what.undo', { time }) : t('undo.what.titled', { title });
    case 'redo':
      return title === null ? t('undo.what.redo', { time }) : t('undo.what.titled', { title });
    case 'incomingSync':
    case 'firstSync':
      return t('undo.what.server', { time });
  }
}

const calendarOf = (names: Directory, id: CalendarId) =>
  names.calendars.find((calendar) => calendar.id === id);

/** The name of the Calendar `id`, as stored. */
function calendarName(names: Directory, id: CalendarId): string {
  return calendarOf(names, id)?.name ?? t('undo.unknownCalendar');
}

/**
 * The toast after an Undo, or after a redo where `redo`: the change it
 * names, and for a change on the server its Calendars, the time, the number
 * of Events and "also on the server" where a Calendar has a server.
 */
export function undoneText(undone: Undone, redo: boolean, names: Directory, now: Date): string {
  const change = undone.namedChange;
  const parts = [changeText(change, undone.title, now)];
  // What names its Event by its title needs no count.
  if (undone.title === null || change.origin.kind === 'import' || onServer(change.origin)) {
    const events = undone.changed.reduce((sum, changed) => sum + changed.events, 0);
    parts.push(tCount('undo.events', events));
  }
  if (!onServer(change.origin)) {
    return t(redo ? 'undo.redone' : 'undo.undone', { what: parts.join(', ') });
  }
  if (
    undone.changed.some((changed) =>
      fromServer(names.accounts, calendarOf(names, changed.calendar)),
    )
  ) {
    parts.push(t('undo.alsoOnServer'));
  }
  const calendars = undone.changed
    .map((changed) => t('undo.calendar', { calendar: calendarName(names, changed.calendar) }))
    .join(', ');
  return t(redo ? 'undo.redoneIn' : 'undo.undoneIn', { calendars, what: parts.join(', ') });
}

/** The toast after an Undo, or after a redo where `redo`, that `reason` blocks. */
export function blockedText(reason: BlockedReason, redo: boolean): string {
  const texts = redo ? 'undo.redoBlocked' : 'undo.blocked';
  switch (reason.kind) {
    case 'changedOnServer':
      return t(`${texts}.changedOnServer`, { title: titleText(reason.title) });
    case 'calendarReadOnly':
      return t(`${texts}.calendarReadOnly`, { calendar: reason.name });
    case 'calendarRemoved':
      return t(`${texts}.calendarRemoved`);
  }
}
