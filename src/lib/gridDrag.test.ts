import { expect, test } from 'vitest';
import type { ShownTimes } from '../core/types';
import type { Shift } from './shownTimes';
import { event, occurrence } from '../test/answers';
import { calendarId, combinedEventKey, recurrenceId as recurrenceIdOf } from '../test/ids';
import { gridId, rescheduleOfDrop, rescheduleOfResize, type GridEvent } from './gridDrag';

const key = combinedEventKey('event-7');

const still: Shift = { years: 0, months: 0, days: 0, milliseconds: 0 };
const monday: ShownTimes = {
  kind: 'timed',
  start: '2026-10-05T09:00:00',
  end: '2026-10-05T10:00:00',
};

/** An Occurrence as FullCalendar hands it back, made from `shownTimes` and shown where `allDay` says. */
function gridEvent(
  shownTimes: ShownTimes,
  allDay: boolean,
  start: Date,
  end: Date | null,
): GridEvent {
  return {
    id: 'grid-7',
    allDay,
    start,
    end,
    extendedProps: { combinedEventKey: key, shownTimes, kind: 'single' },
  };
}

test('FullCalendar’s string ID tells every Occurrence apart, whatever its key holds', () => {
  const of = (key: string, recurrenceId: string | null) =>
    gridId({
      ...occurrence(event({ calendarId: calendarId(1), title: 'Yoga', shownTimes: monday })),
      combinedEventKey: combinedEventKey(key),
      recurrenceId: recurrenceId === null ? null : recurrenceIdOf(recurrenceId),
    });
  const ids = [of('a', null), of('a', 'b'), of('a', 'c'), of('a/b', null), of('a', '/b')];

  expect(new Set(ids).size).toBe(ids.length);
  expect(of('a', 'b')).toBe(of('a', 'b'));
});

test('a drop moves the Event’s start and end by the drag’s shift', () => {
  const by: Shift = { ...still, days: 2, milliseconds: 3_600_000 };
  const oldEvent = gridEvent(monday, false, new Date(2026, 9, 5, 9), new Date(2026, 9, 5, 10));
  const event = gridEvent(monday, false, new Date(2026, 9, 7, 10), new Date(2026, 9, 7, 11));

  expect(rescheduleOfDrop({ event, oldEvent, delta: by })).toEqual({
    combinedEventKey: key,
    recurrenceId: null,
    kind: 'single',
    shownTimes: { kind: 'timed', start: '2026-10-07T10:00:00', end: '2026-10-07T11:00:00' },
  });
});

test('a drop of an Occurrence of a Recurring Event says which one it was, and its Event Kind', () => {
  const occurrence = (start: Date, end: Date): GridEvent => ({
    id: 'grid-7',
    allDay: false,
    start,
    end,
    extendedProps: {
      combinedEventKey: key,
      shownTimes: monday,
      recurrenceId: '2026-10-05T09:00:00',
      kind: 'recurringEvent',
    },
  });
  const oldEvent = occurrence(new Date(2026, 9, 5, 9), new Date(2026, 9, 5, 10));
  const event = occurrence(new Date(2026, 9, 6, 9), new Date(2026, 9, 6, 10));

  expect(rescheduleOfDrop({ event, oldEvent, delta: { ...still, days: 1 } })).toEqual({
    combinedEventKey: key,
    recurrenceId: '2026-10-05T09:00:00',
    kind: 'recurringEvent',
    shownTimes: { kind: 'timed', start: '2026-10-06T09:00:00', end: '2026-10-06T10:00:00' },
  });
});

test('a resize moves each edge by its own shift', () => {
  const oldEvent = gridEvent(monday, false, new Date(2026, 9, 5, 9), new Date(2026, 9, 5, 10));
  const event = gridEvent(monday, false, new Date(2026, 9, 5, 9), new Date(2026, 9, 5, 11, 30));

  expect(
    rescheduleOfResize({
      event,
      oldEvent,
      startDelta: still,
      endDelta: { ...still, milliseconds: 5_400_000 },
    }),
  ).toEqual({
    combinedEventKey: key,
    recurrenceId: null,
    kind: 'single',
    shownTimes: { kind: 'timed', start: '2026-10-05T09:00:00', end: '2026-10-05T11:30:00' },
  });
});

test('a resize from the start keeps the end', () => {
  const oldEvent = gridEvent(monday, false, new Date(2026, 9, 5, 9), new Date(2026, 9, 5, 10));
  const event = gridEvent(monday, false, new Date(2026, 9, 5, 8, 30), new Date(2026, 9, 5, 10));

  expect(
    rescheduleOfResize({
      event,
      oldEvent,
      startDelta: { ...still, milliseconds: -1_800_000 },
      endDelta: still,
    }),
  ).toEqual({
    combinedEventKey: key,
    recurrenceId: null,
    kind: 'single',
    shownTimes: { kind: 'timed', start: '2026-10-05T08:30:00', end: '2026-10-05T10:00:00' },
  });
});

test('a bar resized from the start keeps its last day', () => {
  const holiday: ShownTimes = { kind: 'allDay', start: '2026-10-06', end: '2026-10-09' };
  const oldEvent = gridEvent(holiday, true, new Date(2026, 9, 6), new Date(2026, 9, 9));
  const event = gridEvent(holiday, true, new Date(2026, 9, 4), new Date(2026, 9, 9));

  expect(
    rescheduleOfResize({ event, oldEvent, startDelta: { ...still, days: -2 }, endDelta: still })
      .shownTimes,
  ).toEqual({ kind: 'allDay', start: '2026-10-04', end: '2026-10-09' });
});

test('a drop into the all-day area takes the day it was dropped on', () => {
  const oldEvent = gridEvent(monday, false, new Date(2026, 9, 5, 9), new Date(2026, 9, 5, 10));
  const event = gridEvent(monday, true, new Date(2026, 9, 6), new Date(2026, 9, 7));

  expect(rescheduleOfDrop({ event, oldEvent, delta: { ...still, days: 1 } }).shownTimes).toEqual({
    kind: 'allDay',
    start: '2026-10-06',
    end: '2026-10-07',
  });
});
