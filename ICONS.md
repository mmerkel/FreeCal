# FreeCal's icons

FreeCal's icons are drawn as SVGs kept in the repo. Tauri's build and the tray can't use SVGs, so a script renders the PNGs they need from them. Edit only the SVGs; the PNGs are generated.

## Layout

```
src-tauri/icons/
  generate.sh             renders the four folders below from src/
  generate-dev.sh         generate.sh, then installs the dev launcher's icon
  src/                    the hand-drawn SVGs, the only files to edit
    app.svg               the app icon: window, taskbar, bundles
    tray-base.svg         the tray icon's calendar, under every Status Mark
    mark-<status>.svg     a Status Mark per overall status (ticket 67)
  app/                    generated: <size>x<size>.png, listed in the packaged bundle.icon
  tray/                   generated: <status>.png, built into the binary
  app-dev/, tray-dev/     generated: the same in FreeCal Dev's colours
```

The Status Marks are named after the overall status they show: `mark-synced.svg` (Online and synced), `mark-syncing.svg`, `mark-offline.svg`, `mark-paused.svg` (ticket 203), `mark-sync-error.svg` and `mark-conflict.svg`. Each is drawn on `tray-base.svg` and becomes `tray/<status>.png`, e.g. `tray/sync-error.png`, and `tray-dev/<status>.png`. The window's status indicator shows the same mark files (`src/lib/Toolbar.svelte`), and the sidebar shows the Paused one on a paused Calendar's line (`src/lib/Sidebar.svelte`), so the window and the tray can't drift apart.

**FreeCal Dev**, a build from the repository (ADR 0005), has the same drawings with a purple sheet and a white star. `generate.sh` replaces the two colours of `app.svg` and `tray-base.svg` itself, so there is no second set of SVGs; it fails if one of them no longer has the colours it replaces. Purple, as every Status Mark stands out on it: on orange-red the red Sync Error was hard to see at tray size.

## Generating the PNGs

After changing an SVG, run

```sh
src-tauri/icons/generate.sh
```

and commit the SVG together with the PNGs. The script renders:

- `src/app.svg` into `app/` and `app-dev/` at 32, 48, 64, 128, 256 and 512 pixels.
- every `src/mark-*.svg` on `src/tray-base.svg` into `tray/` and `tray-dev/` at 64×64. The mark takes the lower-right `MARK_FRACTION` of the icon, and a gap of `GAP_FRACTION` around its shape is cut out of the base, so the mark stands apart from the calendar. The tray takes one image per icon and the panel scales it down, to about 22px or 16px. If an icon doesn't read at those sizes, change the SVG; a smaller export doesn't help.

It renders with `tauri icon` from `@tauri-apps/cli`, whose version `package-lock.json` pins, so the same SVG gives the same bytes on every machine. The pre-commit hook runs `generate.sh --check` when a commit changes `src-tauri/icons/`; it fails if a PNG doesn't match its SVG. The warnings `tauri icon` prints about fonts are hidden and don't matter, as long as the SVGs have no text (see below).

For a dev build, `src-tauri/icons/generate-dev.sh` runs `generate.sh` and then copies `app-dev/512x512.png` to `~/.local/share/icons/hicolor/512x512/apps/freecal-dev.png`, the icon of the dev launcher (ticket 28).

To change the app icon sizes, change `APP_SIZES` in `generate.sh` and the lists in `bundle.icon` in `src-tauri/tauri.conf.json` (FreeCal Dev) and `src-tauri/tauri.packaged.conf.json` (FreeCal) together.

## Using the PNGs

- **App icon:** `bundle.icon` lists the `app/` PNGs in `src-tauri/tauri.packaged.conf.json` and the `app-dev/` ones in `src-tauri/tauri.conf.json`. Tauri builds one of the list into the binary as the window icon. The bundles (`.deb`, `.rpm`, AppImage), which only FreeCal has, install each under `share/icons/hicolor/<size>x<size>/apps/`.
- **Tray icons:** the tray code builds the `tray/` PNGs, or for FreeCal Dev the `tray-dev/` ones, into the binary (`include_bytes!`) and shows the one for the current overall status (ticket 23). Until then the tray shows the window icon (`src-tauri/src/tray.rs`).

## What Tauri accepts

- PNGs must be square and **RGBA** (with an alpha channel). An RGB-only or palette PNG fails the build with "icon … is not RGBA". `tauri icon` writes RGBA.
- SVG is **not** accepted in `bundle.icon`.
- `.ico` (Windows) and `.icns` (macOS) are only needed for those platforms. v1 targets Linux. Without `--png`, `npx tauri icon <svg>` generates the full set for every platform; add that to `generate.sh` once Windows or macOS builds are wanted.

## Drawing the SVGs

- Use a square `viewBox` and a transparent background.
- Give `tray-base.svg` and each mark a plain number as `width` on `<svg>` (e.g. `width="512"`, no unit): the script sizes the mark by it.
- A mark's coloured shape holds a white (or, on amber, dark) glyph, so it reads on light and dark panels alike. Conflict is a triangle, and Sync Error and Paused are discs, told apart by their glyphs (an exclamation mark, two bars), so no two differ only by colour.
- Convert any text to paths. The renderer loads system fonts for `<text>`, so the result would depend on the machine that runs the script.
- Check that the app icon still reads at 32×32, and the tray icons at 16×16. Fine detail disappears at small sizes.
- Tray icons must work on light and dark panels (ticket 67).

## Flathub (ticket 28)

A Flatpak build doesn't use Tauri's bundler: the Flatpak manifest installs the icons itself. There `src/app.svg` can be used directly:

```
share/icons/hicolor/scalable/apps/<app-id>.svg
```

The file must be named after the app ID, `io.github.mmerkel.FreeCal` (ADR 0006). Check Flathub's current icon requirements when doing ticket 28.
