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

2026-11-29: Review of c24ff68..0372058.

- Fixed: asking for the tray wrote a `warn` Log line at every close on a desktop without the tray service (GNOME without an extension), whose answer is "no tray", no failure by ADR 0021. `tray_host_registered` (`desktop_watch.rs`) now asks first whether the service is there, as `tray_appearances` does; only a desktop that can't be asked is logged.
- Fixed: a missing window was an `error` Log line in `bring_to_front` and passed over silently in four other places (closing to the background, the tray's Quit, `show_main_window`, the import dialog's parent), which the ticket's grep didn't find. One function, `main_window` (`main.rs`), now gives the window and logs a missing one at `error`; every place goes through it.
- Fixed: the tray icon was made without an image when FreeCal has no window icon, an icon that shows nothing (`tray::show`, `tray.rs`, outside the ticket's grep). It now fails, which `show_tray_icon` logs as for any other tray failure.
- Fixed: a line of the module comment of `desktop_watch.rs` was left unwrapped.
- Declined: logging a close's failures (the settings unreadable, the Unsent Changes uncountable, the desktop not answering about a tray) once rather than at every close, per ADR 0021's "Once per finding". A close is an action of the user, not a scheduled try, so its lines can't fill the Log; ticket 228 settles the repeating tries. Strongest con: a user who closes and reopens often while the cause lasts writes a line each time.
- Declined: a guard against a panic while the Log's writer is held on the same thread, where the hook's write would wait or abort. The writer holds its lock only to write a line, which doesn't panic, and a panic inside the hook aborts rather than recurses. Strongest con: if it ever happens, FreeCal hangs instead of quitting.
- Declined: logging the portal's error in `portal_outcome` (`autostart.rs`) besides failing as `StartAtLoginFailed`. The window shows the failure, and ADR 0021 takes a `map_err(|_| …)` that reports as no silence; logging it too would report it twice. Strongest con: the cause isn't kept for a bug report.
- Declined: logging a panic from before the Log plugin starts. The plugin starts with the Builder; nothing earlier can write the Log. Strongest con: a panic while starting reaches stderr only, and the user sees FreeCal not start.
- Declined: tests for the non-UTF-8 secret and the non-path pick. Both need a Secret Service or a file portal, which the tests don't have; the changes are a `map_err` each. Strongest con: they can regress unseen.
- New terms, for review: **Panic line** (`panic_line`, `core/src/logged.rs`), the Log line of a panic: where it happened and its message through `logged()`; **Discard** (this ticket), code that drops a failure, as `.ok()` or `unwrap_or`; **Activation token** (`activation_token`, `handoff.rs`), the desktop's token that lets a second launch bring the window to the front on Wayland; **Second launch** (Log text in `main.rs`, `handoff.rs`), starting FreeCal while it runs, handed to the running one.

Conformance Breaches: none.

2026-11-29: The user approved the four decisions for review.
