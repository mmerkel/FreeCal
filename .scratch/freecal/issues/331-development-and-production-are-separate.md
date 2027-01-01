# 331: Development and production are separate

**What to build:** A build from the repository is an app of its own, "FreeCal Dev", so that developing never touches the calendars in daily use (ADR 0005, amended 2026-12-31; ADR 0006). One FreeCal and one FreeCal Dev may run in one session.

- **The app ID** of FreeCal Dev is `io.github.mmerkel.FreeCal.Dev`; the installed app keeps `io.github.mmerkel.FreeCal`.
- **Development is the default.** `src-tauri/tauri.conf.json` holds FreeCal Dev's name and app ID, and the packaged build adds a second configuration file with FreeCal's (`tauri build --config …`). So a build made without thinking of it, by an agent or `npx tauri dev`, is always FreeCal Dev. Strongest con: a package built without the second file is a FreeCal Dev; 28's build command names the file, and a check refuses to bundle without it.
- **Everything named after the app follows its app ID,** read from Tauri's configuration (`app.config().identifier`) in one place: the data directory and the Log's (`src-tauri/src/main.rs:957`), the D-Bus name of the hand-off (`handoff.rs`), the keyring schema (`keyring.rs:49`, today the installed app's ID as fixed text), the autostart entry (`autostart.rs`), the tray's ID (`tray.rs:12`). A test fails if the installed app's ID is written as text elsewhere in `src-tauri/src`.
- **Seen by the user:** the window title, the tray's tooltip and About say "FreeCal Dev", and its tray and app icon differ visibly from FreeCal's.
- **No start at login by surprise:** FreeCal Dev's setting is its own, off at first.
- **Existing development data** isn't taken over; the old data directory and keyring entries are deleted by hand, before the first installed FreeCal finds them.
- **Tools and documents:** the `run-freecal` skill's paths, `README` or development notes where they name the data directory, and ADRs 0005 and 0006 ("until then one FreeCal of either kind runs per session" goes). They say that development uses only Radicale or test accounts.

Release: `release-0.1.md`, "What 0.1 includes". ADRs 0005, 0006.

**Blocked by:** none

**Status:** done

**Effort:** M

**Version:** 0.1

- [x] A build from the repository is FreeCal Dev with its own app ID, data directory, Log, keyring entries, autostart entry, tray ID and D-Bus name; a build with the packaged configuration is FreeCal (tests of the names taken from the app ID)
- [x] Both run at once in one session, and a second start of either comes to the front of its own (tried on a private session bus)
- [x] Bundling without the packaged configuration is refused
- [x] The installed app's ID isn't written as text in `src-tauri/src` outside the one place
- [x] FreeCal Dev can be told apart by its name and icon
- [x] `run-freecal`, ADRs 0005 and 0006 and the development notes follow; the old development data directory and keyring entries are named for the user to delete

## Comments

- 2026-12-31: written in session 3 of `.scratch/release-0.1-work-plan.md`.
- 2026-12-31, the user, on FreeCal Dev's icon (asked before the run of part A): the same calendar sheet and star as FreeCal's, the blue replaced by a strong orange-red and the star in white, for the app icon and the tray icon; rendered by `src-tauri/icons/generate.sh`. Strongest con: the Status Mark for a Sync Error may stand out less on orange-red; check it at tray size, and take purple instead of orange-red if it does.
- 2026-12-31: Started from commit c0c62d875b46b52b215152cc2b3074e817086679.
  - Builds on: none.
  - Built: a build from the repository is FreeCal Dev, `io.github.mmerkel.FreeCal.Dev`. FreeCal's name, app ID and icons are in the packaged configuration, `src-tauri/tauri.packaged.conf.json`, added with `--config`. The app ID is read in one place (`AppId`, `src-tauri/src/app_id.rs`), from which come the hand-off's D-Bus name, the keyring schema, the autostart entry and the tray's ID; Tauri itself puts the data directory and the Log under it. The window title, the tray's tooltip, About, the autostart entry's name and the keyring entries' labels show the app's name.
  - Tests: `app_id.rs` reads both configurations, merged as Tauri merges them: names, icons, the refusal to bundle, and that no file of `src-tauri/src` holds the installed app's ID or reads the app ID elsewhere. The keyring test (off until 28) also checks that the other app doesn't find the secret; it passed by hand on a private keyring.
  - Tried on a private session bus and Xvfb with scratch directories: a debug build of each ran at once, with both D-Bus names, data directories and Logs, and tray icons with their own ID and tooltip (a stand-in tray); a second start of either exited and left its own window in front; About says FreeCal Dev. `tauri build` with and without `--bundles deb` is refused at bundling. Not tried: a finished `.deb`, as the packaged build gets past the refusal but Tauri's bundler then stops on this machine ("Can't detect any appindicator library"); noted in 28.
  - 1, decision, for review: FreeCal Dev is **purple** (`#8e24aa`), not orange-red. At 22 and 16 px the red Sync Error mark merged with the orange-red sheet, most on a dark panel, so the condition in the comment above holds. The colour is one line in `generate.sh` (`DEV_SHEET`). Alternative: orange-red. Con: less glaring than orange-red.
  - 2, decision, for review: `npx tauri build` without a second file compiles FreeCal Dev and then fails at bundling, instead of quietly making no package; `--no-bundle` builds the program alone. Alternative: no bundling by default, and a refusal only of `--bundles`. Con: the error comes at the end of the build.
  - 3, decision, for review: the check looks at the configuration, not at the program. `tauri build --no-bundle` followed by `tauri bundle --config src-tauri/tauri.packaged.conf.json` would pack a FreeCal Dev as FreeCal. Alternative: have the packaged build look into the program. Con: that gap stays; 28's one command, `tauri build`, doesn't have it.
  - 4, decision, for review: the D-Bus interface and object of the hand-off are `io.github.mmerkel.Launch` in both apps, as the interface's name has to be fixed text in the source; the bus name tells the apps apart. Con: a name outside the app ID.
  - 5, decision, for review: a keyring entry's label begins with the app's name, "FreeCal Dev: someone on example.org", so that the user can tell the entries apart in the wallet; the shell adds it in place of the core. Alternative: "FreeCal" for both. Con: more than the ticket names.
  - 6, decision, for review: "About FreeCal" in the main menu, "Open FreeCal" in the tray menu and the texts that speak of FreeCal stay in both apps; only what the ticket lists changes. Con: the menu says "About FreeCal" and the dialog "About FreeCal Dev". The dialog's title is "About" for the moment before the name is read.
  - Also changed: `run-freecal`'s private D-Bus session starts no services any more. The desktop's portals were started on it and brought an accessibility launcher that uses the user's own runtime directory, the danger its "Gotchas" describe, and left `ksecretd` processes behind.
  - **Side effect on the user's desktop:** the socket of their accessibility bus, `/run/user/1000/at-spi/bus_0`, is gone, found after the trial runs. Most likely these runs removed it, through that launcher; whether this one or an earlier run of `run-freecal` that day isn't known. Until the next login, a screen reader or other accessibility tool may not reach newly started apps. Nothing was restarted or repaired.
  - New terms (code only): **AppId** (new term), the app ID of this build and what is named after it (`src-tauri/src/app_id.rs`). (glossary, Internals): **packaged configuration** (new term), the second configuration file that makes a build FreeCal instead of FreeCal Dev.
  - Rules from changed decisions (ADR 0005, one FreeCal per session is now one of each app): the hand-off's D-Bus name, `run-freecal` (`SKILL.md`, `freecal.sh`), the spec's "One running FreeCal", ADRs 0005 and 0006, `README.md`, `ICONS.md`.
  - **For the user to delete by hand, before the first installed FreeCal runs** (nothing was deleted):
    - `~/.local/share/io.github.mmerkel.FreeCal`, the old development data, which the installed FreeCal would open as its own;
    - the wallet entries labelled "FreeCal: … on …" (attribute `xdg:schema` = `io.github.mmerkel.FreeCal.Account`), if there are any; they weren't looked up;
    - left from earlier names, in nobody's way: `~/.local/share/org.freecal.app`, `~/.local/share/FreeCal`, `~/.local/share/FreeCal-*`, `~/.cache/FreeCal`, `~/.cache/FreeCal-*`, `~/.config/freecal`.
    - No autostart entry of FreeCal exists. The dev launcher `~/.local/share/applications/freecal.desktop` still works, now for FreeCal Dev; `src-tauri/icons/generate-dev.sh` gives it the purple icon.
  - Switched-off tests: none off or on. Conformance Breaches: none.
- 2026-12-31: Review of c0c62d8..5771609.
  - **Whether `run-freecal` could still reach the user's runtime directory: yes, until this review.** The bus without services stopped the desktop's launchers, but `freecal.sh` passed on the user's `XDG_RUNTIME_DIR`, and `SKILL.md` had the test keyring started by hand in it. Fixed: everything `freecal.sh` starts gets a runtime directory of its own, without the variables that point into the user's or name their session. Checked with `strace` over a whole start and over the test keyring: no access to `/run/user/1000`.
  - Fixed: `freecal.sh` stopped every program named `freecal` on each `start`, `restart` and `stop`, so also the installed FreeCal in daily use. It now stops the one it started, by PID (tried beside another process of that name).
  - Fixed: new command `freecal.sh run PROGRAM`, for the test keyring, on the run's bus, runtime directory and a data directory of its own.
  - Fixed: "Start at login" in an agent's run wrote the user's `~/.config/autostart`. A run now has its own config directory, with the user's GTK settings and fonts linked in; a screenshot before and after is pixel-identical.
  - Fixed: the test of the app ID in one place let FreeCal Dev's ID pass as text in any file, which both apps would then share; now only `app_id.rs` may name it.
  - Fixed: the test of the refusal to bundle runs the command and checks that it fails and names the packaged configuration, rather than that there is one.
  - Fixed: a missing window at the setting of its title was passed over in silence; it is logged at `error` as elsewhere (`main_window`).
  - Fixed: `generate.sh` hid a failed copy of the PNGs after deleting the old ones.
  - Fixed: comments and documents: which PNGs are bundled and built in (`ICONS.md`, `generate.sh`), what "FreeCal" means in `handoff.rs`, what keeps the secrets apart (`keyring.rs`), and ADR 0005's sentence on a D-Bus session of its own, which had left out the installed FreeCal. `AppId` no longer derives what nothing uses.
  - Why a test holds "the app ID is written in one place" ("Invariants"): a type can't see text in the source, and a pre-commit check would have to merge the two configurations a second time to know the ID.
  - Declined: `AppId` instead of text in `handoff::claim`, `tray::show` and `StartAtLogin`, and one managed value for it: the hand-off's test needs a bus name of its own. Con: another text could be passed there.
  - Declined: tests of the data directory, Log, D-Bus name, autostart entry and tray ID per app. Tauri names the first two, the rest take `AppId` in `main.rs`, and the source test keeps other IDs out. Con: a wrong wiring in `main.rs` shows only in a trial.
  - Declined: comparing the pictures in the icon test, as `generate.sh --check` renders them; the refusal's command in Windows' shell, as 0.1 is for Linux; naming decision 3's gap in ADR 0006, as 28 names it.
  - Until 28, both apps' windows report the class `freecal`, so the dev launcher's purple icon would also show for an installed FreeCal; 28 has a box for it.
  - Rules from changed decisions, with the how: the hand-off takes the app ID as its bus name; the core's file lock is per data directory, so per app; `freecal.sh` stops by PID; `SKILL.md`, the spec, the ADRs, `README.md` and `ICONS.md` name both apps.
  - Decisions 1 to 6 stay for review. Stop: none; no later ticket of part A builds on one of them beyond names, texts and a few places.
  - **More on the user's desktop** (nothing repaired or stopped): their keyring's directory `/run/user/1000/keyring` has no `control` socket any more and changed at 20:06, during the run. Most likely a test keyring started by the old instructions removed it; the keyring itself still runs. Two `ksecretd` processes (129494 and 150257, started 19:59 and 20:16) are left from test runs of 330. Logging out and in clears all of it.
  - New terms (glossary): **FreeCal Dev** (new term), the app a build from the repository makes, beside the installed FreeCal. (glossary, Internals): **app ID** (new term), the reverse-domain name the desktop knows an app by; older than this ticket. (code only): **app name** (new term), "FreeCal" or "FreeCal Dev", from Tauri's `productName`; **keyring schema** (new term), the attribute that marks a keyring entry as this app's.
  - Switched-off tests: none off or on. Conformance Breaches: none. Follow-up tickets: none.
- 2026-12-31, the user, on decision 1: purple is OK. No code changes.
- 2026-12-31, the user has deleted the old FreeCal passwords in the GNOME keyring and the old development data directory, so nothing named above is left that the first installed FreeCal would find.
- 2027-01-01, the user, on decisions 2 to 6: OK as built. The terms are approved; **FreeCal Dev**, **app ID** and **packaged configuration** are in `GLOSSARY.md`.
