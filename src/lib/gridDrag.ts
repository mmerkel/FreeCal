/**
 * What FullCalendar reports when the user drops or resizes an Occurrence, as
 * the Occurrence and the `ShownTimes` to reschedule it to.
 */
import type {
  CombinedEventKey,
  EventKind,
  Occurrence,
  RecurrenceId,
  ShownTimes,
} from '../core/types';
import { shownTimesAfterDrag, type Shift } from './shownTimes';

/** The parts of FullCalendar's `EventApi` that a drop or resize needs. */
export interface GridEvent {
  id: string;
  allDay: boolean;
  start: Date | null;
  end: Date | null;
  /** The grid gives each Occurrence its Combined Event Key, `recurrenceId`, `kind` and `shownTimes` here. */
  extendedProps: Record<string, unknown>;
}

export interface Reschedule {
  combinedEventKey: CombinedEventKey;
  /** Which Occurrence of a Recurring Event it is, as its Occurrence has it. */
  recurrenceId: RecurrenceId | null;
  /** Its Event Kind, which says whether the move asks the Scope Prompt. */
  kind: EventKind;
  shownTimes: ShownTimes;
}

/**
 * The ID FullCalendar keeps for an Occurrence: its Event's Combined Event
 * Key with its recurrence ID, so that each Occurrence is told apart. The
 * only place the window makes a string of a Combined Event Key; nothing
 * reads it back.
 */
export function gridId(occurrence: Occurrence): string {
  return JSON.stringify([occurrence.combinedEventKey, occurrence.recurrenceId]);
}

/** The Combined Event Key of an Occurrence's Event; the grid gives it in `extendedProps`. */
export function combinedEventKeyOf(event: Pick<GridEvent, 'extendedProps'>): CombinedEventKey {
  return event.extendedProps.combinedEventKey as CombinedEventKey;
}

/** Which Occurrence of a Recurring Event this is; the grid gives it in `extendedProps`. */
export function recurrenceIdOf(event: Pick<GridEvent, 'extendedProps'>): RecurrenceId | null {
  const id = event.extendedProps.recurrenceId;
  return typeof id === 'string' ? (id as RecurrenceId) : null;
}

/** The Event Kind of an Occurrence; the grid gives it in `extendedProps`. */
export function kindOf(event: Pick<GridEvent, 'extendedProps'>): EventKind {
  return event.extendedProps.kind as EventKind;
}

export function rescheduleOfDrop(dropped: {
  event: GridEvent;
  oldEvent: GridEvent;
  delta: Shift;
}): Reschedule {
  return reschedule(dropped.event, dropped.oldEvent, dropped.delta, dropped.delta);
}

export function rescheduleOfResize(resized: {
  event: GridEvent;
  oldEvent: GridEvent;
  startDelta: Shift;
  endDelta: Shift;
}): Reschedule {
  return reschedule(resized.event, resized.oldEvent, resized.startDelta, resized.endDelta);
}

function reschedule(event: GridEvent, oldEvent: GridEvent, startBy: Shift, endBy: Shift) {
  const start = event.start!;
  // The grid sets `forceEventDuration`, which gives every Occurrence an end.
  const end = event.end ?? start;
  const shownTimes = shownTimesAfterDrag(
    oldEvent.extendedProps.shownTimes as ShownTimes,
    oldEvent.allDay,
    {
      allDay: event.allDay,
      start,
      end,
      startBy,
      endBy,
    },
  );
  return {
    combinedEventKey: combinedEventKeyOf(event),
    recurrenceId: recurrenceIdOf(event),
    kind: kindOf(event),
    shownTimes,
  };
}
