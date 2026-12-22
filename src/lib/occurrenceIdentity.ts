/**
 * The window's three uses of an Occurrence Identity beyond its `event`, the
 * Event whose History it reads and whose writes it names: a string to tell
 * Occurrences apart by, comparing two whole by it, and whether it opens an
 * Event whole. Otherwise the window only hands an identity back to the core.
 * None of them looks at which Occurrence an identity identifies, and review
 * holds that no other module of the window looks at its recurrence ID.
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

/**
 * Whether `identity` opens an Event whole, by its ID alone, as the Asks
 * First dialog opens one, rather than one Occurrence of it.
 */
export function opensWhole(identity: OccurrenceIdentity): boolean {
  return identity.recurrenceId === undefined;
}
