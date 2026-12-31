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

**Status:** ready-for-agent

**Effort:** M

**Version:** 0.1

- [ ] A build from the repository is FreeCal Dev with its own app ID, data directory, Log, keyring entries, autostart entry, tray ID and D-Bus name; a build with the packaged configuration is FreeCal (tests of the names taken from the app ID)
- [ ] Both run at once in one session, and a second start of either comes to the front of its own (tried on a private session bus)
- [ ] Bundling without the packaged configuration is refused
- [ ] The installed app's ID isn't written as text in `src-tauri/src` outside the one place
- [ ] FreeCal Dev can be told apart by its name and icon
- [ ] `run-freecal`, ADRs 0005 and 0006 and the development notes follow; the old development data directory and keyring entries are named for the user to delete

## Comments

- 2026-12-31: written in session 3 of `.scratch/release-0.1-work-plan.md`.
- 2026-12-31, the user, on FreeCal Dev's icon (asked before the run of part A): the same calendar sheet and star as FreeCal's, the blue replaced by a strong orange-red and the star in white, for the app icon and the tray icon; rendered by `src-tauri/icons/generate.sh`. Strongest con: the Status Mark for a Sync Error may stand out less on orange-red; check it at tray size, and take purple instead of orange-red if it does.
