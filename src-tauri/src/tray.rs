//! FreeCal's tray icon: a StatusNotifierItem through Tauri, which KDE Plasma
//! shows natively (US-108). A left click opens the window; a right click
//! opens the menu. Linux gives the icon clicks only through the KSNI backend
//! of Tauri's tray crate, which `Cargo.toml` turns on. The icon's status is
//! ticket 23.

use tauri::AppHandle;
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, TrayIconBuilder, TrayIconEvent};

/// The tray icon's ID, by which the shell finds it.
pub const TRAY: &str = "freecal";

/// What the user picked in the tray menu.
pub enum TrayChoice {
    OpenFreeCal,
    /// Sync now, of every server Account.
    SyncNow,
    Quit,
}

const OPEN_FREECAL: &str = "open-freecal";
const SYNC_NOW: &str = "sync-now";
const QUIT: &str = "quit";

/// Puts FreeCal's icon in the tray, with `on_choice` for its menu and its
/// left click, which picks Open FreeCal.
pub fn show(app: &AppHandle, on_choice: fn(&AppHandle, TrayChoice)) -> tauri::Result<()> {
    // The shell has no translations yet; the labels hold no `_`, which the
    // menu would read as a shortcut marker.
    let menu = Menu::with_items(
        app,
        &[
            &MenuItem::with_id(app, OPEN_FREECAL, "Open FreeCal", true, None::<&str>)?,
            &MenuItem::with_id(app, SYNC_NOW, "Sync now", true, None::<&str>)?,
            &MenuItem::with_id(app, QUIT, "Quit", true, None::<&str>)?,
        ],
    )?;
    let tray = TrayIconBuilder::with_id(TRAY)
        .menu(&menu)
        .tooltip("FreeCal")
        .on_menu_event(move |app, event| {
            let choice = match event.id().as_ref() {
                OPEN_FREECAL => TrayChoice::OpenFreeCal,
                SYNC_NOW => TrayChoice::SyncNow,
                QUIT => TrayChoice::Quit,
                _ => return,
            };
            on_choice(app, choice);
        })
        .on_tray_icon_event(move |icon, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                ..
            } = event
            {
                on_choice(icon.app_handle(), TrayChoice::OpenFreeCal);
            }
        });
    // FreeCal's own icon until the status icons of ticket 23; the bundle
    // always has one, and a tray icon without an image would show nothing.
    let icon = app.default_window_icon().ok_or_else(|| {
        tauri::Error::InvalidIcon(std::io::Error::other("FreeCal has no window icon"))
    })?;
    tray.icon(icon.clone()).build(app)?;
    Ok(())
}
