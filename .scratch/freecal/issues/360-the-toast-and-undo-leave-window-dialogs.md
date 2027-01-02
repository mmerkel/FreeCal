# 360: The toast, and Undo and redo, leave Window Dialogs

**What to build:** Window Dialogs (`src/lib/windowDialogs.svelte.ts`) also holds the message at the bottom of the window, and what Ctrl+Z and Ctrl+Shift+Z do. Neither is a dialog. Each becomes a module of its own; nothing the user sees changes.

- **`WindowToast`** (`src/lib/windowToast.svelte.ts`) holds the one toast shown: a confirmation, which goes after a while, or a problem, which stays until dismissed; and dismisses it. It knows nothing of dialogs or Undo.
- **`WindowUndo`** (`src/lib/windowUndo.ts`) takes Ctrl+Z and Ctrl+Shift+Z to the core, one after the other, and says the reply in the `WindowToast`, with "Redo" where it offers it. It is given the question whether a dialog is open as a function, and does nothing while one is.
- **Window Dialogs** uses the `WindowToast` and knows nothing of `WindowUndo`. `App.svelte` makes the three and connects them.
- **Not here:** 332's toast, whose content comes from the core through the Window Model, and how the two are stacked.

Spec: "Undo"; "Implementation Decisions". `GLOSSARY.md`: Window Dialogs.

**Blocked by:** none

**Status:** ready-for-agent

**Effort:** S

**Version:** 0.1

- [ ] Window Dialogs has no Undo, redo or toast of its own left; dependencies run one way, as above
- [ ] The Undo and redo tests of `windowDialogs.test.ts` move to `windowUndo.test.ts`, on the fake core and a real `WindowToast`; those of Window Dialogs read the toast from the `WindowToast` they pass in
- [ ] `App.events.test.ts` still proves with a real dialog that Ctrl+Z does nothing while one is open
- [ ] `GLOSSARY.md`'s Window Dialogs no longer has the message at the bottom of the window

## Comments

- 2027-01-02, with the user: from the architecture review before part C (`/improve-codebase-architecture`, grilled candidate by candidate).
- 2027-01-02: the user approved `WindowToast` and `WindowUndo` (code only). Strongest con: no bug is fixed. If 0.1 takes too long, this and 362 are the first to drop, as nothing depends on them.
