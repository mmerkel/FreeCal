/**
 * What FullCalendar reports when the user drops or resizes an Occurrence, as
 * the Occurrence and the `ShownTimes` to reschedule it to.
 */
import type {
  EventEntryId,
  EventKind,
  Occurrence,
  OccurrenceName,
  ShownTimes,
} from '../core/types';
import { nameText } from './occurrenceName';
import { shownTimesAfterDrag, type Shift } from './shownTimes';

/** The parts of FullCalendar's `EventApi` that a drop or resize needs. */
export interface GridEvent {
  id: string;
  allDay: boolean;
  start: Date | null;
  end: Date | null;
  /** The grid gives each Occurrence its `event`, `name`, `kind` and `shownTimes` here. */
  extendedProps: Record<string, unknown>;
}

export interface Reschedule {
  /** The ID of the Event it belongs to, as its Occurrence has it. */
  event: EventEntryId;
  /** Its Occurrence Name, as its Occurrence has it. */
  name: OccurrenceName;
  /** Its Event Kind, which says whether the move asks the Scope Prompt. */
  kind: EventKind;
  shownTimes: ShownTimes;
}

/**
 * The ID FullCalendar keeps for an Occurrence: its Occurrence Name as a
 * string, which tells each Occurrence apart.
 */
export function gridId(occurrence: Occurrence): string {
  return nameText(occurrence.name);
}

/** The ID of the Event an Occurrence belongs to; the grid gives it in `extendedProps`. */
export function eventOf(event: Pick<GridEvent, 'extendedProps'>): EventEntryId {
  return event.extendedProps.event as EventEntryId;
}

/** The Occurrence Name of an Occurrence; the grid gives it in `extendedProps`. */
export function nameOf(event: Pick<GridEvent, 'extendedProps'>): OccurrenceName {
  return event.extendedProps.name as OccurrenceName;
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
    event: eventOf(event),
    name: nameOf(event),
    kind: kindOf(event),
    shownTimes,
  };
}
