# 227: The window's failures are reported

**What to build:** The window follows ADR 0021 ("No failure is silent"). Ticket of 2026-11-29, from writing the ADR. Today 7 places swallow a failure: `catch {}` in `EventEditor.svelte:116`, `when.ts:155`, `windowModel.svelte.ts:406`, and `.catch(() => {})` on `discardImport` (`windowDialogs.svelte.ts:583`), `windowFailedToStart`, the start-at-login change and `showWindow` (`windowModel.svelte.ts:209, 251, 324`). `ChangeJournalDialog.svelte` goes in 182 and is left out.

- **Open question, for the user:** the window can't write the Log (it has no permission, by design), so the ADR's third case has no way out of the window. Proposed: a core command that writes one `warn` line for the window, its text passed through `logged()`, at most a fixed number of lines per run. Strongest con: content in the window is untrusted, so a window taken over by hostile content could fill the Log, which starts again empty at its size limit and so loses the lines before; the cap per run bounds that. The other way: the window never logs, and each failure is shown (a toast) or is no failure with a comment saying why; its con is a toast for failures the user can't act on, such as `showWindow`.
- Each place above, and each `catch` that turns an error into a fallback (`grep -rn "catch" src --include=*.ts --include=*.svelte`), is no failure or reported by the ADR's order.
- `CODING_STANDARDS.md`, "Failures", gains the window's patterns (`catch {}`, `.catch(() => {})`) and the answer to the open question.

Spec: "Untrusted content". ADR 0021.

**Blocked by:** none

**Status:** needs-triage

**Effort:** S

- [ ] The open question is decided and written into ADR 0021
- [ ] Every swallowed failure in `src/` is no failure or reported; the ticket comment lists each with how
- [ ] `CODING_STANDARDS.md`, "Failures", names the window's patterns

## Comments
