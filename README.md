# FreeCal

An offline-first desktop calendar for Linux. FreeCal shows Local, CalDAV and Google Calendars in one Google-Calendar-like view, keeps a local copy of every Calendar so it works without a network, and syncs both ways when it can. When a change made in FreeCal and a change on the server can't both be kept, it asks instead of guessing, and every change it sends to a server can be undone.

## Status

Early development. FreeCal launches and shows an empty month view, but it can't hold or sync Events yet. It is not ready for use.

## Building and running

You need:

- Rust (stable, 1.92 or newer)
- Node.js (a current LTS release) and npm
- The system packages Tauri needs on Linux, such as WebKitGTK. See Tauri's [prerequisites](https://v2.tauri.app/start/prerequisites/).
- OpenSSL's development files (`libssl-dev` on Debian and Ubuntu, `openssl-devel` on Fedora), for connections to CalDAV servers
- For the tests, the [Radicale](https://radicale.org) CalDAV server, installed for `python3` (`pip install --user 'radicale>=3.6,<3.9'`; the tests fail with older and newer versions). The tests start it themselves; `FREECAL_RADICALE_PYTHON` names another Python to run it with.
- For the licence check, [cargo-deny](https://github.com/EmbarkStudios/cargo-deny) (`cargo install cargo-deny --locked`)

Then:

```sh
npm install
npx tauri dev                 # run with live reload
npx tauri build --no-bundle   # build the program without a package
```

Both make **FreeCal Dev**, an app of its own beside an installed FreeCal, with a purple icon and its own data directory (`~/.local/share/io.github.mmerkel.FreeCal.Dev` on Linux), keyring entries and start at login ([ADR 0005](docs/adr/0005-one-running-freecal-per-session.md)). Use it only with Radicale or test accounts, never with the calendars you rely on.

A package of FreeCal itself needs the packaged configuration; bundling without it is refused:

```sh
npx tauri build --config src-tauri/tauri.packaged.conf.json
```

Checks:

```sh
cargo test --workspace
cargo clippy --workspace --all-targets
RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps --document-private-items
cargo fmt --all --check
cargo deny check licenses
npm run lint
npm run check
npm test
```

## How it is built

A Rust core holds all domain logic and the Local Store (one SQLite database). A thin Tauri shell exposes it to a Svelte 5 frontend, which draws the calendar with FullCalendar.

- [`.scratch/freecal/spec.md`](.scratch/freecal/spec.md): what 1.0 is meant to do, and the decisions behind it
- [`.scratch/freecal/release-0.1.md`](.scratch/freecal/release-0.1.md): what the first version, 0.1, includes
- [`.scratch/freecal/issues/`](.scratch/freecal/issues/): the tickets
- [`docs/adr/`](docs/adr/): architecture decisions
- [`GLOSSARY.md`](GLOSSARY.md): the project's terms (Account, Calendar, Event, Occurrence, ...)

Most of the code is written with [Claude Code](https://claude.com/claude-code), an AI coding assistant, working from the spec and tickets above. A human writes the spec, makes the design decisions and reviews every change. The agent's workflow (specs and tickets, code review, TDD, domain modelling) comes from Matt Pocock's [skills](https://github.com/mattpocock/skills). Commits it helped with carry a `Co-Authored-By: Claude` trailer.

## Licence

Copyright © 2026 Matthias Merkel

FreeCal is free software: you can redistribute it and/or modify it under the terms of the GNU General Public License as published by the Free Software Foundation, either version 3 of the License, or (at your option) any later version. See [`LICENSE`](LICENSE).

The agent skills in [`.claude/skills/`](.claude/skills/) are Matt Pocock's, except `run-freecal`, and are under the MIT License; see [`.claude/skills/LICENSE-mattpocock-skills`](.claude/skills/LICENSE-mattpocock-skills).
