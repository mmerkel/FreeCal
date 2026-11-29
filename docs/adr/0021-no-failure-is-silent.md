# No failure is silent

Decided on 2026-11-29, after tickets 219 and 220 found failures accepted silently: a recurrence ID left out of the Excluded Dates without a word, and Excluded Dates dropped whole when an edit moved them. The first now writes a Log line; the second now fails the edit. Both fixes were right, and they show that "log it" is not the answer to every failure.

A **failure** is any point where a value or an action the input, the user or FreeCal itself asked for doesn't happen as asked: a value left out, an input skipped, a fallback taken in place of what was read, a write or a call that returned an error. An attempt whose failure is one of its expected answers, such as trying to read a value first as a time zone name and then as an offset, is no failure while some answer is taken; it is one when no answer is.

- **Every failure is reported** by exactly one of the following, chosen in this order, the first that fits:
  1. **Failing or showing it to the user**, where the user would expect the action to have happened: the action fails with an error the window shows, or the failure becomes a Sync Error, a Send Failure or a Conflict. Data the user made or the server holds that would be lost is always this case, as moving the Excluded Dates is.
     A **Local Store malfunction** (a stored value its readers can't read though the reader and the Store Check let none in; not a Conformance Breach, which is a known gap a ticket ends) is a bug, so the damage is kept small (decided 2026-11-29, ticket 225): an action that can still be done without the value is done without it, and what it left out is reported at `error`, such as an Event sent without a stored rule FreeCal can't expand, its Recurring Event becoming a single Event rather than staying unsent until a new version of FreeCal; an action that can't, fails as above, such as a send without a `DTSTART` that reads. Reading the value fails as above, so the window shows it.
  2. **Returning it**, where a caller can decide: the reader lists what it doesn't carry over in `DROPPED` or reports an RFC violation, a writer returns what it leaves out (`LeftOut`), a function returns a `Result` or a report of what it skipped. The caller then reports it by this same rule.
  3. **A Log line**, only where FreeCal goes on on purpose and nothing above the code can act on it, such as a server resource ignored, a login left in the keyring after adding its Account failed, or a window that didn't hide.
- **A Log line is no excuse.** A Log line where case 1 or 2 fits is a finding, as silence is. Nothing reads the Log back (`GLOSSARY.md`), so a failure only logged is one the user never learns of; it is chosen only where the user loses nothing by not learning of it.
- **Log Levels.** Every Log line has one of three, and the Log keeps all three, from the core and from the shell:
  - `error`: FreeCal broke a rule of its own, such as a Local Store the Store Check rejects or a step that can't fail failing. It is a bug.
  - `warn`: FreeCal couldn't do what the user or a server would expect, and went on: a sync or a send that failed, a server resource ignored, a value left out, a window call that failed.
  - `info`: something outside FreeCal broke a rule and FreeCal dealt with it in full, such as RFC violations it read past.
  `debug` and `trace` aren't used: a level the Log doesn't keep would be silence again.
- **Once per finding.** A failure about something stored is logged when it is first found, not again at every sync that finds it again, as an Ignored Resource is recorded once. A failure that repeats, such as an Account failing to sync, is logged when it begins and when its cause changes, not at every try. The Log starts again empty once it reaches its size limit, so repeated lines push out the ones that mattered.
- **What a Log line holds.** IDs, hrefs and file names, passed through `logged()` (`core/src/logged.rs`), and error messages, but no Event content: no title, description, location or attendee. The Log is a plain text file a user may attach to a bug report.
- **Tested.** A Log line holding untrusted content is built by a function of its own (as `ignored_line` in `core/src/sync/caldav/mod.rs`) that a test checks, so what `logged()` does to it can't rot unseen. A line of fixed text and an error message needs none.
- **The window's Log lines** (decided 2026-11-29). The window has no permission to write the Log, so the core has a command that writes one `warn` line for it, its text passed through `logged()`, at most 100 lines per run of FreeCal, then one line saying the rest are left out. A window taken over by hostile content can write no more than the cap.
- **Ignoring a result is explicit.** A Rust `let _ =` on a `Result` or another `#[must_use]` value is refused by Clippy's `let_underscore_must_use` in the pre-commit checks. Where a result is ignored on purpose, the line carries `#[expect(clippy::let_underscore_must_use, reason = "…")]` naming why that is no failure by the rule above; a reason that only says "best effort" is a finding. Discarding an error by `.ok()`, `unwrap_or…`, `filter_map` or an early `return`/`continue` can't be linted and is checked in review (`CODING_STANDARDS.md`, "Failures").

## Consequences

- The Log's filter in the shell (`log_plugin`, `src-tauri/src/main.rs`) keeps `info` and above from the core and the shell; until now it kept `warn` from the core only, so the RFC violations logged at `info` never reached the Log.
- Existing code follows by tickets 224 (panics and the shell), 225 and 226 (the core's discards), 227 (the window, through the core's command) and 228 (the scheduled sync's `Syncing Account … failed`, written at every try).

## Considered Options

- **Log every failure**: one rule and easy to check, but a Log line is the cheapest fix, so it would stand in for failing or showing the failure where the user loses data; the user never reads the Log.
- **Show every failure to the user**: nothing is hidden, but a user can't act on a server's RFC violation or a window that didn't hide, and would learn to dismiss the messages.
- **The window never logs**: no command a hostile window could use, but each of its failures would be a toast, also where the user can't act on it, such as the window failing to show itself.
- **Leave it to judgement case by case**: no rule to write, but it is what let tickets 219 and 220 accept failures silently.
- **`debug` for the noisy cases**: keeps the Log short, but a level the Log doesn't keep is silence; "once per finding" keeps it short instead.
- **More Clippy lints** (`map_err_ignore`, `unused_result_ok`): `map_err(|_| …)` still reports a failure, only without its cause, so it isn't silence; `.ok()` used as a value is no failure in itself. Neither is worth an `expect` on each of their many correct uses.
