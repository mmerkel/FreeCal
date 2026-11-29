# 224: Panics and the shell's failures reach the Log

**What to build:** The shell follows ADR 0021 ("No failure is silent"). Ticket of 2026-11-29, from writing the ADR.

- **Panics:** a panic hook installed with the Log writes the panic's message and location at `error` before the default hook runs, from the core's threads and the shell's alike. A panic in the core today reaches stderr only, which a desktop user never sees.
- **The shell's discards:** each `.ok()`, `unwrap_or…`, `find_map`/`filter` and `Err(_) =>` in `src-tauri/src/` (`autostart.rs`, `desktop_watch.rs`, `handoff.rs`, `main.rs`; `grep -nE "\.ok\(\)|unwrap_or|Err\(_\)"`) is either no failure by the ADR (an attempt with another answer taken; a comment says so where it isn't plain) or reported by the ADR's order: failing, returning, or a Log line.

Spec: "Untrusted content". ADR 0021. `CODING_STANDARDS.md`, "Failures".

**Blocked by:** none

**Status:** done

**Effort:** S

- [x] A panic on any thread writes one `error` line to the Log; a test drives the hook's line-building function
- [x] Every discard in `src-tauri/src/` is no failure or reported; the ticket comment lists each with how
- [x] No Log line holds Event content

## Comments

Started from commit c24ff68.

Decisions, for review:

- **The panic's message goes through `logged()`**, quoted and cut to 200 characters, as untrusted text. Strongest con: a message built from a value the code read (an `unwrap` on an error whose text holds a title, say) still lands in the Log, only escaped and cut; keeping out every message would leave a panic's line without its cause. Error messages hold no Event content by ADR 0021, so a panic's message holds none where code follows it.
- **The panic's line-building function is `panic_line` in the core's `core/src/logged.rs`**, beside `logged()`, which stays the core's own; the shell installs the hook (`log_panics`, `src-tauri/src/main.rs`) as the first thing in `main`. Strongest con: the core's public interface grows by a function only the shell uses; making `logged()` public instead would let the shell build Log lines of untrusted text without a tested function of their own.
- **A secret in the keyring that isn't UTF-8 is a `KeyringError`**, no longer read past with replacement characters (`keyring.rs`, `secret`). Strongest con: a login someone else stored with a non-UTF-8 password now fails reading rather than sending a mangled password, which would have failed too, at the server.
- **A picked import file that is no local path is `ImportUnreadable` naming it**, no longer taken as a cancel (`import_path`, `main.rs`). Strongest con: `ImportUnreadable` is said of a file that couldn't be read; this is one that couldn't even be opened, the same to the user.

The shell's discards (`grep -nE "\.ok\(\)|unwrap_or|Err\(_\)|find_map|filter|let .* else|eprintln"` in `src-tauri/src/`, tests left out):

- `handoff.rs`, the launch's working directory (`unwrap_or_default`): now a `warn` Log line, sent on as empty. Nothing reads it before ticket 30.
- `handoff.rs`, the activation token from the environment (`find_map`, `.ok()`, `filter`): not set or empty is no failure (a launch from a terminal); one that isn't Unicode is now a `warn` Log line (`activation_token`).
- `handoff.rs`, the token on D-Bus (`unwrap_or_default`, `filter`): no failure, an empty token stands for none; comments say so.
- `autostart.rs`, `StartAtLogin::current` (`.ok()?` twice): reported, returned as `None`, which `set_start_at_login` fails as `StartAtLoginFailed` that the window shows.
- `autostart.rs`, `portal_outcome` (`let Ok … else`, `bool::try_from(…).ok()`): reported, `NotDone` fails as `StartAtLoginFailed`.
- `autostart.rs`, `write_entry`'s `NotFound` on deleting: no failure, the entry is already gone.
- `desktop_watch.rs`, `tray_present` (`unwrap_or(false)`): now a `warn` Log line; closing then quits.
- `desktop_watch.rs`, the session monitor's `session-state` (`.ok()`): a change without one is now a `warn` Log line.
- `desktop_watch.rs`, five watches that couldn't start (`eprintln!`): now `warn` Log lines.
- `keyring.rs`, `secret` (`let Some … else`): no item is no failure, no login stored; `from_utf8_lossy`: now a `KeyringError` (decision above).
- `main.rs`, `show_tray_icon`'s lock (`unwrap_or_else(PoisonError::into_inner)`): no failure, the lock guards no data; comment says so. Its `eprintln!` when the icon can't show: now a `warn` Log line.
- `main.rs`, `runs_in_background` (`is_ok_and`): settings unreadable is now a `warn` Log line; closing then quits.
- `main.rs`, `set_start_at_login` (`map_err(|_| …)`): reported, `StartAtLoginFailed`.
- `main.rs`, `import_path` (`.ok()`): now returned, `ImportUnreadable` (decision above).
- `main.rs`, `run_import` (`Err(_) =>`): no failure, the error is returned to the window on the next line; comment says so.
- `main.rs`, `unsent_changes_wait` (`is_ok_and`): uncountable is now a `warn` Log line; closing quits and the Unsent Changes stay in the Local Store.
- `main.rs`, the tray's Quit (`is_visible().unwrap_or(false)`): now a `warn` Log line; FreeCal quits at once.
- `main.rs`, `close_main_window` (`let Some(core) … else`): no failure, without a Core the start failed and closing quits.
- `main.rs`, `bring_to_front` (`let Some(window) … else`): now an `error` Log line, the window always exists.
- `main.rs`, `set_activation_token` (`let Ok … else`): a token holding a NUL is now a `warn` Log line; the window shows without it.
- `main.rs`, `hand_off_or_serve` (`eprintln!`): now a `warn` Log line.
- `main.rs`, the Local Store that won't open (`eprintln!`): reported, shown on the startup error screen; the stderr line stays for running from a terminal.

No Log line added holds Event content: they hold error messages, environment variable names and fixed text; the panic's message goes through `logged()`.

Conformance Breaches: none.
