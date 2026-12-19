/**
 * The window's two uses of an Occurrence Name, which it otherwise only
 * hands back to the core: a string to tell Occurrences apart by, and
 * comparing two whole by it. Neither looks at which Occurrence a name names.
 * Review holds that no other module of the window does.
 */
import type { OccurrenceName } from '../core/types';

/**
 * `name` as a string, its fields in a fixed order, equal for equal names.
 * Nothing reads it back. Only the top-level fields are sorted, which is
 * enough while each holds a plain value; a nested field would need sorting
 * too.
 */
export function nameText(name: OccurrenceName): string {
  return JSON.stringify(Object.entries(name).sort(([a], [b]) => (a < b ? -1 : 1)));
}

/** Whether `a` and `b` are the same Occurrence Name, compared whole. */
export function sameName(a: OccurrenceName, b: OccurrenceName): boolean {
  return nameText(a) === nameText(b);
}
