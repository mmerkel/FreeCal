/**
 * How the window words an Event's History (ADR 0023, "An Event's
 * History"): what made each line, from its Snapshot's origin, which the
 * Calendar History window (ticket 207) reuses, and each Field Group's old
 * and new value. Titles, Locations and descriptions are stored fields:
 * they go into the texts of `t`, which the window shows as text only.
 */
import type {
  EventHistoryLine,
  FieldGroupChange,
  ScheduleShown,
  SnapshotOrigin,
} from '../core/types';
import { t } from '../i18n';
import { describeRepeat } from './repeat';
import { asDate, describeShownTimes } from './shownTimes';

/** What made a Snapshot of origin `origin`, in words. */
export function originText(origin: SnapshotOrigin): string {
  switch (origin.kind) {
    case 'userAction':
      return t(`history.origin.${origin.action}`);
    case 'import':
      return t('history.origin.import');
    case 'undo':
      return t('history.origin.undo');
    case 'redo':
      return t('history.origin.redo');
    case 'incomingSync':
    case 'firstSync':
      return t('history.origin.server');
  }
}

/**
 * What made the line `line` of an Event's History, in words. A move
 * between Calendars reads from the Event's side: the version it began, in
 * the target Calendar, came "from another calendar"; the one it ended, in
 * the source Calendar, went "to another calendar".
 */
export function lineOriginText(line: EventHistoryLine): string {
  const { origin, change } = line;
  return origin.kind === 'userAction' &&
    origin.action === 'movedBetweenCalendars' &&
    change.kind === 'appeared'
    ? t('history.origin.movedFromAnotherCalendar')
    : originText(origin);
}

/** An Event Schedule as a line shows it: when, how it repeats, and the dates it leaves out. */
function scheduleText(schedule: ScheduleShown): string {
  const format = new Intl.DateTimeFormat(undefined, { dateStyle: 'medium' });
  const excluded = schedule.excludedDates.map((date) =>
    format.format(asDate(Temporal.PlainDate.from(date).toPlainDateTime())),
  );
  return [
    describeShownTimes(schedule.shownTimes),
    describeRepeat(schedule.repeat, schedule.customRepeat),
    excluded.length > 0 ? t('history.excluded', { dates: excluded.join(', ') }) : undefined,
  ]
    .filter((part) => part !== undefined)
    .join(', ');
}

/**
 * A Field Group's change as its name and either its old and new value, or
 * that it changed in details FreeCal doesn't show (an Event Time Zone, a
 * custom repeat rule, a description's formatting), or in fields it doesn't
 * show at all.
 */
export type FieldGroupChangeTexts =
  ({ group: string } & ChangedLines) | { group: string; unshown: string };

/** An old and a new value, as a line of the History shows them. */
type ChangedLines = {
  before: string;
  after: string;
  /** Whether a value has several lines, so old and new show one above the other. */
  stacked: boolean;
  /** Whether lines both values share were left out before `before` and `after`, and after them. */
  cutStart: boolean;
  cutEnd: boolean;
};

/**
 * A Field Group's change in words; an empty value reads "none". Of values
 * with several lines, those both share at the start and at the end are
 * left out (`changedLines`), so a long description shows what changed.
 */
export function fieldGroupChangeTexts(change: FieldGroupChange): FieldGroupChangeTexts {
  if (change.group === 'unshown') {
    return { group: t(`history.field.${change.of}`), unshown: t('history.unshownChange') };
  }
  if (change.group === 'unimplemented') {
    return { group: t('history.field.unimplemented'), unshown: t('history.unimplementedChange') };
  }
  const texts = valueTexts(change);
  return { group: texts.group, ...changedLines(texts.before, texts.after) };
}

/**
 * The lines of `before` and `after` without those both share at the start
 * and at the end, leaving at least one line of each.
 */
function changedLines(before: string, after: string): ChangedLines {
  const old = before.split('\n');
  const now = after.split('\n');
  let start = 0;
  while (start < old.length - 1 && start < now.length - 1 && old[start] === now[start]) start++;
  let end = 0;
  while (
    end < old.length - 1 - start &&
    end < now.length - 1 - start &&
    old[old.length - 1 - end] === now[now.length - 1 - end]
  ) {
    end++;
  }
  return {
    before: old.slice(start, old.length - end).join('\n'),
    after: now.slice(start, now.length - end).join('\n'),
    stacked: old.length > 1 || now.length > 1,
    cutStart: start > 0,
    cutEnd: end > 0,
  };
}

/** A Field Group's name, its old value and its new one. */
function valueTexts(change: Exclude<FieldGroupChange, { group: 'unshown' | 'unimplemented' }>): {
  group: string;
  before: string;
  after: string;
} {
  const shown = (value: string) => (value === '' ? t('history.empty') : value);
  switch (change.group) {
    case 'times':
      return {
        group: t('history.field.times'),
        before: scheduleText(change.before),
        after: scheduleText(change.after),
      };
    case 'title':
    case 'location':
    case 'description':
      return {
        group: t(`history.field.${change.group}`),
        before: shown(change.before),
        after: shown(change.after),
      };
  }
}
