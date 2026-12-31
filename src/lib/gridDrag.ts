/**
 * What FullCalendar reports when the user drops or resizes an Occurrence, as
 * the Occurrence and the `ShownTimes` to reschedule it to.
 */
import type {
  Occurrence,
  OccurrenceIdentity,
  OccurrenceReference,
  ShownTimes,
} from '../core/types';
import { identityText } from './occurrenceIdentity';
import { shownTimesAfterDrag, type Shift } from './shownTimes';

/** The parts of FullCalendar's `EventApi` that a drop or resize needs. */
export interface GridEvent {
  id: string;
  allDay: boolean;
  start: Date | null;
  end: Date | null;
  /** The grid gives each Occurrence its `reference`, `title` and `shownTimes` here. */
  extendedProps: Record<string, unknown>;
}

export interface Reschedule {
  /**
   * Its Occurrence Reference, as the grid read it: the core refuses the move
   * if the Occurrence changed since. Its Occurrence Kind says whether the move
   * asks the Scope Prompt.
   */
  reference: OccurrenceReference;
  /** Its title, as the grid read it. */
  title: string;
  shownTimes: ShownTimes;
}

/**
 * The ID FullCalendar keeps for an Occurrence: its Occurrence Identity as a
 * string, which tells each Occurrence apart.
 */
export function gridId(occurrence: Occurrence): string {
  return identityText(occurrence.reference.identity);
}

/** The Occurrence Reference of an Occurrence; the grid gives it in `extendedProps`. */
export function referenceOf(event: Pick<GridEvent, 'extendedProps'>): OccurrenceReference {
  return event.extendedProps.reference as OccurrenceReference;
}

/** The Occurrence Identity of an Occurrence, from its Occurrence Reference. */
export function identityOf(event: Pick<GridEvent, 'extendedProps'>): OccurrenceIdentity {
  return referenceOf(event).identity;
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
    reference: referenceOf(event),
    title: event.extendedProps.title as string,
    shownTimes,
  };
}
