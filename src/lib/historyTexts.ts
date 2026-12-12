/**
 * How the window words an Event's History (ADR 0018, "An Event's
 * History"): what made each line, from its Snapshot's origin, which the
 * Calendar History window (ticket 207) reuses, and each Field Group's old
 * and new value. Titles, Locations and descriptions are stored fields:
 * they go into the texts of `t`, which the window shows as text only.
 */
import type { FieldGroupChange, ScheduleShown, SnapshotOrigin } from '../core/types';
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
    case 'incomingSync':
    case 'firstSync':
      return t('history.origin.server');
  }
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

/** A Field Group's change as its name, its old value and its new one; an empty value reads "none". */
export function fieldGroupChangeTexts(change: FieldGroupChange): {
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
