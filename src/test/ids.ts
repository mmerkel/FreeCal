import type { AccountId, CalendarId, EventEntryId, RecurrenceId, SnapshotId } from '../core/types';

// Only the core makes IDs and keys; tests make them up with these.
export const accountId = (id: number) => id as AccountId;
export const calendarId = (id: number) => id as CalendarId;
export const eventEntryId = (id: number) => id as EventEntryId;
/** A recurrence ID; the window never looks inside one. */
export const recurrenceId = (id: string) => id as RecurrenceId;
export const snapshotId = (id: number) => id as SnapshotId;
