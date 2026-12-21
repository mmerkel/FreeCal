/**
 * The window's two uses of a whole Occurrence Identity, which it otherwise
 * only hands back to the core and reads the `event` of, the Event its
 * details open: a string to tell Occurrences apart by, and comparing two
 * whole by it. Neither looks at which Occurrence an identity identifies.
 * Review holds that no other module of the window does either.
 */
import type { OccurrenceIdentity } from '../core/types';

/**
 * `identity` as a string, equal for equal identities: a recurrence ID left
 * undefined counts as absent, as the core leaves an absent one out. Nothing
 * reads it back.
 */
export function identityText(identity: OccurrenceIdentity): string {
  return JSON.stringify([identity.event, identity.recurrenceId ?? null]);
}

/** Whether `a` and `b` are the same Occurrence Identity, compared whole. */
export function sameIdentity(a: OccurrenceIdentity, b: OccurrenceIdentity): boolean {
  return identityText(a) === identityText(b);
}
