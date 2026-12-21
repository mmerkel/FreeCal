/**
 * The window's two uses of an Occurrence Identity, which it otherwise only
 * hands back to the core and reads the `event` of to open the details: a
 * string to tell Occurrences apart by, and comparing two whole by it.
 * Neither looks at which Occurrence an identity identifies. Review holds
 * that no other module of the window does.
 */
import type { OccurrenceIdentity } from '../core/types';

/**
 * `identity` as a string, its fields in a fixed order, equal for equal
 * identities: a field left undefined counts as absent, as the core leaves
 * an absent recurrence ID out. Nothing reads it back. Only the top-level
 * fields are sorted, which is enough while each holds a plain value; a
 * nested field would need sorting too.
 */
export function identityText(identity: OccurrenceIdentity): string {
  return JSON.stringify(
    Object.entries(identity)
      .filter(([, value]) => value !== undefined)
      .sort(([a], [b]) => (a < b ? -1 : 1)),
  );
}

/** Whether `a` and `b` are the same Occurrence Identity, compared whole. */
export function sameIdentity(a: OccurrenceIdentity, b: OccurrenceIdentity): boolean {
  return identityText(a) === identityText(b);
}
