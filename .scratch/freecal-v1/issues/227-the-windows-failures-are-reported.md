# 227: The window's failures are reported

**What to build:** The window follows ADR 0021 ("No failure is silent"). Ticket of 2026-11-29, from writing the ADR. Today 7 places swallow a failure: `catch {}` in `EventEditor.svelte:116`, `when.ts:155`, `windowModel.svelte.ts:406`, and `.catch(() => {})` on `discardImport` (`windowDialogs.svelte.ts:583`), `windowFailedToStart`, the start-at-login change and `showWindow` (`windowModel.svelte.ts:209, 251, 324`). `ChangeJournalDialog.svelte` goes in 182 and is left out.

- **The window's Log lines** (decided with the user on 2026-11-29, ADR 0021, "The window's Log lines"): the window can't write the Log itself, so a core command writes one `warn` line for it, its text passed through `logged()`, at most 100 lines per run of FreeCal, then one line saying the rest are left out. Strongest con: a window taken over by hostile content can still write up to the cap, and the Log starts again empty at its size limit, so it could push out the lines before.
- Each place above, and each `catch` that turns an error into a fallback (`grep -rn "catch" src --include=*.ts --include=*.svelte`), is no failure or reported by the ADR's order.
- `CODING_STANDARDS.md`, "Failures", gains the window's patterns (`catch {}`, `.catch(() => {})`) and the command.

Spec: "Untrusted content". ADR 0021.

**Blocked by:** none

**Status:** done

**Effort:** S

- [x] The open question is decided and written into ADR 0021
- [x] The core command writes the window's line through `logged()`, with the cap; a test meets the cap
- [x] Every swallowed failure in `src/` is no failure or reported; the ticket comment lists each with how
- [x] `CODING_STANDARDS.md`, "Failures", names the window's patterns

## Comments

- 2026-11-29: The user chose the core command with a cap per run (the recommendation). The cap of 100 lines is the ticket writer's choice, for review.
- 2026-11-29: Started from commit fb0e251.
- 2026-11-29, built:
  - Decisions, for review:
    1. A failed settings write whose stored settings then fail to be read back shows a longer message saying the window may show settings FreeCal won't open with (`settings.saveAndReadBackFailed`), case 1, not a Log line. Strongest con: one more message for a rare double failure.
    2. Re-reading the open Event's details tells `eventNotFound` (the details close, as before) from any other failure, which now leaves the details as last read and shows the read failure, as the grid's reads do. Strongest con: the details may show an outdated Event while the failure shows in the read-failure line, which the user may not connect to them.
    3. Sync now that fails to start is a Log line, not shown: the core's command can't fail, only the IPC under it, which every other call would show too. Strongest con: the user pressed Sync now and sees nothing happen.
    4. About without the version it failed to read writes a Log line and says the rest. Strongest con: About shows no version and no reason.
    5. `logFailure`'s own `.catch`, for a Log line the core can't write, is the one end of the order and stays empty. Strongest con: a failure there leaves no trace at all.
    6. The window's Log line holds the error as the core gave it (`{"code":"windowNotShown"}`), not the translated message, since Log lines are English. Strongest con: less readable than the message.
    7. The quit's fallbacks stay: Sync Statuses that fail to be read are the window's own (no failure, another answer taken), and a failed send before quitting counts everything as still waiting, which the quit dialog shows (case 1). Strongest con: the reason the send failed is in neither.
  - New term: **Window Log Lines** (new term), the Log lines the window writes through the core in one run of FreeCal, at most 100, then one saying the rest are left out (`WindowLogLines`, `core/src/logged.rs`).
  - The core command: `Core::log_window_failure` (`core/src/lib.rs`) writes the line `WindowLogLines::next` gives, its text through `logged()`; the shell's `log_window_failure` and the window's `logWindowFailure` call it; the window's handler is `logFailure` (`src/lib/logFailure.ts`). The test in `logged.rs` meets the cap.
  - Each place, with how (`grep -rn "catch" src`, plus `.then(…, () => {})` and `void` core calls):
    - `EventEditor.svelte:116` (until date) and `when.ts:155` (`whenOf`): no failure, fields not filled in yet, which the editor shows as its problem; comments say so.
    - `windowModel.svelte.ts`, `#readOpenedEvent`: `eventNotFound` closes the details, else the read failure shows (decision 2).
    - `windowModel.svelte.ts`, `windowFailedToStart` and `showWindow`: Log line through `logFailure`.
    - `windowModel.svelte.ts`, start at login: the empty `.catch` after `.finally` went; the pending flag clears in a `.finally` after the handlers that show the failure.
    - `windowModel.svelte.ts`, settings read back after a failed write: shown (decision 1).
    - `windowDialogs.svelte.ts`, `discardImport`: Log line; the shell lets go of the file at the next import.
    - `windowDialogs.svelte.ts`, `version` for About: Log line (decision 4).
    - `windowDialogs.svelte.ts`, `quit`: no failure / shown (decision 7), comments say so.
    - `App.svelte` and `Sidebar.svelte`, `void core.syncNow(…)`: Log line (decision 3).
    - `CalendarGrid.svelte`, `.catch(() => redraws++)`: no failure in the grid; its owner (`WindowDialogs::reschedule`) shows why it refused, or the user cancelled.
    - `newestRead.ts`: no failure, an older read's failure is overtaken by the newer read's answer.
    - `colourScheme.ts`'s `() => {}`: no failure, nothing to stop following.
    - Every other `catch (error)` (`AddAccountDialog`, `EventDetails`, `EventEditor` save, `ImportDialog`, `Sidebar`, `undo.ts`, `windowDialogs` 363 to 740, `quitAnyway`) already shows the failure. `ChangeJournalDialog.svelte` is left to 182.
  - Also: `isErrorCode` (`src/core/types.ts`) tells a core error by its code, replacing `undo.ts`'s own check; the test "details close once their Event is gone" now fails with `eventNotFound`.
  - Switched-off tests: none off, none on. Departures from the layout plan: none; its line for 227 names the code.
  - Conformance Breaches: none.
- 2026-11-29: Review of fb0e251..faae14d.
  - Fixed: the window's following of its close (`App.svelte`'s `onQuitAsked`, `void stopping.then(…)`) left a failure unhandled, which the list above missed: should the window fail to follow it, closing the window while Unsent Changes wait may do nothing. The Window Dialogs now follow it (`WindowDialogs::followQuitAsked`, `src/lib/windowDialogs.svelte.ts`) and show the failure where a failed quit shows (`app.closeNotFollowed`, case 1: the user would expect the close to quit). Test: "a close the window can’t follow says so" (`src/App.quit.test.ts`).
  - Fixed: the doc comment of the step that reads the open Event's details again (`#readOpenedEvent`, `src/lib/windowModel.svelte.ts`) still said it says the Event is gone on any failure; it now says so for `eventNotFound` only (decision 2).
  - Fixed: the test of a settings write whose stored settings fail to be read back checked only part of the message; it checks the whole. The test of a Log line the core can't write says it relies on Vitest failing on an unhandled rejection.
  - Declined: one function for `.catch(logFailure(core, 'Sync now failed to start'))`, in `App.svelte` and `Sidebar.svelte`. Two one-line calls; a function of its own would only pass them on. Strongest con: the two texts could drift apart.
  - Declined: moving `isErrorCode` out of `src/core/types.ts`, whose header names the generated types: the file already holds the hand-written `Unbranded` of the same interface, and both tell about the core's types. Strongest con: the header doesn't say the file holds functions.
  - Declined: only the window's error, not its fixed English text, passed through `logged()`. One rule for the whole text, since a window taken over by hostile content chooses both. Strongest con: the fixed text reads quoted as if untrusted.
  - Declined: the cap written as `WINDOW_LOG_LINES` in the doc of `Core::log_window_failure` (`core/src/lib.rs`) instead of "100": the constant is crate-private and the ADR names the number. Strongest con: a change to the cap has two places to change.
  - Declined: import order in `App.svelte` and `windowModel.svelte.ts`; no standard or check names one.
  - Decision 3 (Sync now that fails to start is a Log line) stays for review, as the Standards review found it the closest to the ADR's case 1.
  - New terms: **Window Log Lines** (new term), as above. None from the review.
  - Follow-ups: none.
  - Conformance Breaches: none.
