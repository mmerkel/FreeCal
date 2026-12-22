// The types of the Rust core's application interface, generated from the
// Rust ones (see core/src/typescript.rs).
import type { ErrorCode } from './types.generated';

export type * from './types.generated';

/**
 * `T` with plain numbers and strings in place of its branded IDs and keys,
 * and a plain object in place of an opaque value such as an
 * `OccurrenceVersion`, as serialized samples and JSON fixtures have them.
 */
export type Unbranded<T> = T extends number
  ? number
  : T extends string & { readonly __brand: string }
    ? string
    : T extends string | boolean
      ? T
      : T extends readonly (infer Item)[]
        ? Unbranded<Item>[]
        : T extends { readonly __brand: string }
          ? object
          : { [Key in keyof T]: Unbranded<T[Key]> };

/** Whether `error`, as a core command rejected with it, is the error `code`. */
export function isErrorCode(error: unknown, code: ErrorCode['code']): boolean {
  return typeof error === 'object' && error !== null && 'code' in error && error.code === code;
}
