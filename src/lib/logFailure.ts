import type { CoreApi } from '../core/CoreApi';

/**
 * A handler for a failure the window goes on from on purpose and that
 * nothing above it can act on (ADR 0021, case 3): it writes a `warn` Log
 * line through the core saying `what` failed and the error as given. `what`
 * is a fixed English text, as every Log line is; the core passes the line
 * through `logged()`.
 */
export function logFailure(
  core: Pick<CoreApi, 'logWindowFailure'>,
  what: string,
): (error: unknown) => void {
  return (error) => {
    core.logWindowFailure(`${what}: ${errorForLog(error)}`).catch(() => {
      // The Log is the last report of ADR 0021's order: a Log line that
      // can't be written has nowhere left to go.
    });
  };
}

/** `error` as a Log line shows it: an error code as the core gave it, else its text. */
function errorForLog(error: unknown): string {
  return typeof error === 'object' && error !== null && !(error instanceof Error)
    ? JSON.stringify(error)
    : String(error);
}
