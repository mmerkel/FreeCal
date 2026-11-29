# 227: The window's failures are reported

**What to build:** The window follows ADR 0021 ("No failure is silent"). Ticket of 2026-11-29, from writing the ADR. Today 7 places swallow a failure: `catch {}` in `EventEditor.svelte:116`, `when.ts:155`, `windowModel.svelte.ts:406`, and `.catch(() => {})` on `discardImport` (`windowDialogs.svelte.ts:583`), `windowFailedToStart`, the start-at-login change and `showWindow` (`windowModel.svelte.ts:209, 251, 324`). `ChangeJournalDialog.svelte` goes in 182 and is left out.

- **The window's Log lines** (decided with the user on 2026-11-29, ADR 0021, "The window's Log lines"): the window can't write the Log itself, so a core command writes one `warn` line for it, its text passed through `logged()`, at most 100 lines per run of FreeCal, then one line saying the rest are left out. Strongest con: a window taken over by hostile content can still write up to the cap, and the Log starts again empty at its size limit, so it could push out the lines before.
- Each place above, and each `catch` that turns an error into a fallback (`grep -rn "catch" src --include=*.ts --include=*.svelte`), is no failure or reported by the ADR's order.
- `CODING_STANDARDS.md`, "Failures", gains the window's patterns (`catch {}`, `.catch(() => {})`) and the command.

Spec: "Untrusted content". ADR 0021.

**Blocked by:** none

**Status:** ready-for-agent

**Effort:** S

- [x] The open question is decided and written into ADR 0021
- [ ] The core command writes the window's line through `logged()`, with the cap; a test meets the cap
- [ ] Every swallowed failure in `src/` is no failure or reported; the ticket comment lists each with how
- [ ] `CODING_STANDARDS.md`, "Failures", names the window's patterns

## Comments

- 2026-11-29: The user chose the core command with a cap per run (the recommendation). The cap of 100 lines is the ticket writer's choice, for review.
