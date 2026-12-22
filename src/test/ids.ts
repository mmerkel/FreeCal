import type {
  AccountId,
  CalendarId,
  EventEntryId,
  EventFingerprint,
  EventKind,
  OccurrenceIdentity,
  OccurrenceReference,
  OccurrenceVersion,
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
/**
 * An Occurrence Version, as the core serializes one: the Entry Version IDs
 * `event` and `exception`. The window never looks inside one.
 */
export const occurrenceVersion = (event: number | null, exception: number | null = null) =>
  ({ event, exception }) as unknown as OccurrenceVersion;
/** The Occurrence Reference of `identity` and `kind`, read at `version`. */
export const occurrenceReference = (
  identity: OccurrenceIdentity,
  kind: EventKind,
  version: OccurrenceVersion = occurrenceVersion(identity.event),
): OccurrenceReference => ({ identity, version, kind });
