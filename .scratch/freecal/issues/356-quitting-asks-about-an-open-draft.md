# 356: Quitting asks about an open draft

**What to build:** Quitting FreeCal with an Event editor open whose draft differs from what it started with drops the draft without a word, in every way to quit: Quit in the main menu, Quit in the tray menu, and closing the window when that quits FreeCal. Closing the editor itself asks "Discard changes?" in the same case, and closing the window into the background keeps the draft (ADR 0016). Quitting should ask too, in the window, which the tray's Quit then shows from the background as it does for Unsent Changes.

- **The shell decides without the window today** (`quitting`, `src-tauri/src/main.rs`): with nothing unsent, the tray's Quit and the close end FreeCal at once. So it has to learn from the window that a draft is open, or ask it each time.
- **An import running under "Working…"** is in the same place: Quit in the main menu does nothing while it runs, while the tray's Quit and the close end FreeCal in the middle of it if nothing is unsent.
- **To decide with the user:** whether to ask at all, the text, and its order with the quit dialog. Logout and shutdown never ask.

Spec: "Quitting" and "Event editor" under Frontend. ADRs 0016, 0021.

**Blocked by:** none

**Status:** needs-triage

**Effort:** S

**Version:** unassigned

- [ ] With a changed draft open, each way to quit asks before the draft is lost; "Keep editing" keeps FreeCal running with the draft as it was
- [ ] With an unchanged draft or none, quitting is as today
- [ ] The tray's Quit and the close don't end FreeCal in the middle of an import
- [ ] A window that doesn't answer never keeps FreeCal from quitting; logout and shutdown don't ask

## Comments

- 2027-01-01: From the review of 18. Strongest con: the tray's Quit and the close then depend on the window's answer also with nothing unsent, and the spec says that the tray's Quit ends FreeCal at once then.
- 2027-01-01, the user: not in 0.1; later, perhaps 0.4.
