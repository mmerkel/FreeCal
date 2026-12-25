import type {
  AccountId,
  CalendarId,
  EventEntryId,
  EventFingerprint,
  EventKind,
  OccurrenceIdentity,
  OccurrenceReference,
  RecurrenceId,
  SnapshotId,
} from '../core/types';

// Only the core makes IDs and recurrence IDs; tests make them up with these.
export const accountId = (id: number) => id as AccountId;
export const calendarId = (id: number) => id as CalendarId;
export const eventEntryId = (id: number) => id as EventEntryId;
/** A recurrence ID; the window never looks inside one. */
export const recurrenceId = (id: string) => id as RecurrenceId;
export const snapshotId = (id: number) => id as SnapshotId;
/** An Event Fingerprint; the window never looks inside one. */
export const eventFingerprint = (hash: string) => hash as EventFingerprint;
/** The Occurrence Reference of `identity` and `kind`, read at `snapshot`. */
export const occurrenceReference = (
  identity: OccurrenceIdentity,
  kind: EventKind,
  snapshot: SnapshotId = snapshotId(1),
): OccurrenceReference => ({ identity, snapshot, kind });
