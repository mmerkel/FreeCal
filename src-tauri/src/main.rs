//! The Tauri shell: exposes the core application interface to the frontend as
//! commands and forwards the core's Signals as Tauri events.

mod app_id;
#[cfg(target_os = "linux")]
mod autostart;
#[cfg(target_os = "linux")]
mod desktop_watch;
#[cfg(target_os = "linux")]
mod handoff;
mod keyring;
#[cfg(all(test, target_os = "linux"))]
mod test_bus;
mod tray;

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use app_id::AppId;
use chrono::NaiveDate;
use freecal_core::{
    Account, AccountId, AddedAccount, AvailableCalendar, CalDavLogin, Calendar, CalendarId,
    ChangesToServer, Colour, Core, ErrorCode, EventDraft, EventEntryId, EventHistoryLine,
    ExceptionCounts, ExistingEvents, ImportFile, ImportOutcome, ImportPreview, ImportSummary,
    Occurrence, OccurrenceDetails, OccurrenceIdentity, OccurrenceReference, ScopeChoice, Settings,
    SettingsUpdate, ShownTimes, SidebarState, Signal, SignalSink, SyncStatuses, SyncTrigger,
    SystemClock, UndoReply, View, link_allowed,
};
use tauri::{AppHandle, Emitter, Manager, State, WindowEvent};
use tauri_plugin_dialog::DialogExt;
use tauri_plugin_log::log;
use tauri_plugin_opener::OpenerExt;

/// The Tauri event on which Signals reach the frontend.
const SIGNAL_EVENT: &str = "freecal://signal";

/// The Tauri event that asks the frontend to quit as Quit in the main menu
/// does, when the tray's Quit or closing the window would quit with Unsent
/// Changes waiting.
const QUIT_ASKED_EVENT: &str = "freecal://quit-asked";

/// How often the core checks whether the local date changed. A sleep of the
/// thread doesn't count the time the computer was suspended, so a short
/// period also catches waking up on a new day soon.
const DATE_CHECK_PERIOD: Duration = Duration::from_secs(10);

/// How long the thread that runs the scheduled syncs waits at most before
/// it checks for a due poll again. Like [`DATE_CHECK_PERIOD`], short enough
/// to notice soon after a sleep that a poll is due.
const SYNC_CHECK_PERIOD: Duration = Duration::from_secs(10);

/// The window starts hidden and the frontend shows it once it knows the
/// appearance, so that it never flashes the wrong theme. Should the frontend
/// never get that far, the window is shown after this time anyway.
const SHOW_WINDOW_FALLBACK: Duration = Duration::from_secs(5);

/// The label of FreeCal's one window in `tauri.conf.json`.
const MAIN_WINDOW: &str = "main";

struct ForwardToFrontend(AppHandle);

impl SignalSink for ForwardToFrontend {
    fn send(&self, signal: Signal) {
        // Signals are fire-and-forget: with no window open they are dropped,
        // which is no error. A Signal that can't be sent leaves the window
        // showing what it read before, and nothing above can act on it.
        if let Err(error) = self.0.emit(SIGNAL_EVENT, signal) {
            log::warn!("Couldn't send a Signal to the window: {error}");
        }
    }
}

/// Whether the desktop session ends, by logout or shutdown, as the Desktop
/// Watch reports it. Then closing the window quits at once, without trying
/// to send the Unsent Changes, which stay in the Local Store (spec:
/// "Quitting").
#[derive(Default)]
struct SessionEnding(AtomicBool);

/// Why the core couldn't open its Local Store. Managed only then, in place
/// of the [`Core`], and the window shows it on the startup error screen.
struct StartupFailure(ErrorCode);

/// Whether the window shows the startup error screen: because the core
/// couldn't open its Local Store, or because the window's own start failed.
/// Then closing the window quits FreeCal, which has nothing to keep running
/// for.
#[derive(Default)]
struct StartupFailed(AtomicBool);

/// Whether the window has been shown since FreeCal started. Once it has,
/// the fallback of [`show_main_window_later`] does nothing: the user may have
/// closed the window to the tray since.
#[derive(Default)]
struct WindowShown(AtomicBool);

/// The file the user picked to import, with its latest preview. It is held
/// here, so that the window never handles paths or the parsed Events: it
/// can't make the shell read any other file.
#[derive(Default)]
struct PickedImport(Mutex<Option<PickedFile>>);

struct PickedFile {
    file: ImportFile,
    preview: Option<ImportPreview>,
}

/// Failures reach the frontend as codes it translates, never as English text.
type CommandResult<T> = Result<T, ErrorCode>;

/// Writes a `warn` Log line for the window, which can't write the Log
/// itself (ADR 0021, "The window's Log lines").
#[tauri::command]
fn log_window_failure(core: State<Core>, text: String) {
    core.log_window_failure(&text);
}

#[tauri::command]
fn today(core: State<Core>) -> String {
    core.today().to_string()
}

#[tauri::command]
fn last_used_view(core: State<Core>) -> CommandResult<View> {
    core.last_used_view().map_err(ErrorCode::from)
}

#[tauri::command]
fn set_last_used_view(core: State<Core>, view: View) -> CommandResult<()> {
    core.set_last_used_view(view).map_err(ErrorCode::from)
}

#[tauri::command]
fn sidebar(core: State<Core>) -> CommandResult<SidebarState> {
    core.sidebar().map_err(ErrorCode::from)
}

#[tauri::command]
fn set_sidebar(core: State<Core>, sidebar: SidebarState) -> CommandResult<()> {
    core.set_sidebar(sidebar).map_err(ErrorCode::from)
}

#[tauri::command]
fn settings(core: State<Core>) -> CommandResult<Settings> {
    core.settings().map_err(ErrorCode::from)
}

/// Changes the settings. Start at login is turned on or off on the desktop
/// first, and kept only when that worked; the portal may ask the user, so
/// that step waits on a thread of its own. The window allows one such change
/// at a time.
#[tauri::command]
async fn update_settings(app: AppHandle, update: SettingsUpdate) -> CommandResult<Settings> {
    if let Some(on) = update.start_at_login {
        let desktop = app.clone();
        tauri::async_runtime::spawn_blocking(move || set_start_at_login(&desktop, on))
            .await
            // A panic there is a bug, as it would be in a command of its own.
            .expect("turning start at login on or off panicked")?;
    }
    let settings = app
        .state::<Core>()
        .update_settings(update)
        .map_err(ErrorCode::from)?;
    show_tray_icon(&app, settings.run_in_background);
    Ok(settings)
}

/// Puts FreeCal's icon in the tray while background running is on, and
/// takes it out while it is off: the icon stands for keeping running.
/// Returns whether the icon is in the tray. Startup, a settings change and
/// a tray coming up may call it at once, so one call runs at a time, lest
/// two of them make an icon each.
fn show_tray_icon(app: &AppHandle, on: bool) -> bool {
    static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());
    // The lock guards no data, so one a panic left poisoned is as good.
    let _turn = ONE_AT_A_TIME
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let app_id = AppId::of(app.config());
    let id = app_id.as_str();
    if !on {
        app.remove_tray_by_id(id);
        return false;
    }
    if app.tray_by_id(id).is_some() {
        return true;
    }
    match tray::show(app, id, on_tray_choice) {
        Ok(()) => true,
        Err(error) => {
            log::warn!("Couldn't show the tray icon: {error}");
            false
        }
    }
}

/// Whether closing the window keeps FreeCal running in the background.
/// When the settings can't be read, it doesn't: closing quits rather than
/// risk FreeCal running on unseen, and there is no tray icon. That is
/// logged, as nothing above can act on it.
fn runs_in_background(core: &Core) -> bool {
    match core.settings() {
        Ok(settings) => settings.run_in_background,
        Err(error) => {
            log::warn!("Couldn't read whether to run in the background, so it doesn't: {error}");
            false
        }
    }
}

#[cfg(target_os = "linux")]
fn set_start_at_login(app: &AppHandle, on: bool) -> CommandResult<()> {
    let config_dir = app
        .path()
        .config_dir()
        .map_err(|_| ErrorCode::StartAtLoginFailed)?;
    autostart::StartAtLogin::current(
        AppId::of(app.config()).as_str(),
        &app.package_info().name,
        &config_dir,
    )
    .ok_or(ErrorCode::StartAtLoginFailed)?
    .set(on)
}

#[cfg(not(target_os = "linux"))]
fn set_start_at_login(_app: &AppHandle, _on: bool) -> CommandResult<()> {
    Err(ErrorCode::StartAtLoginFailed)
}

#[tauri::command]
fn list_accounts(core: State<Core>) -> CommandResult<Vec<Account>> {
    core.list_accounts().map_err(ErrorCode::from)
}

/// Runs a core request that talks to a server or the keyring, which can take
/// long, on a thread of its own, so that the window and other commands go on
/// meanwhile.
async fn off_the_ui_thread<T: Send + 'static>(
    app: AppHandle,
    request: impl FnOnce(&Core) -> freecal_core::Result<T> + Send + 'static,
) -> CommandResult<T> {
    tauri::async_runtime::spawn_blocking(move || request(&app.state::<Core>()))
        .await
        // A panic there is a bug, as it would be in a command of its own.
        .expect("a core request panicked")
        .map_err(ErrorCode::from)
}

#[tauri::command]
async fn add_caldav_account(app: AppHandle, login: CalDavLogin) -> CommandResult<AddedAccount> {
    off_the_ui_thread(app, move |core| core.add_caldav_account(&login)).await
}

#[tauri::command]
async fn available_calendars(
    app: AppHandle,
    account_id: i64,
) -> CommandResult<Vec<AvailableCalendar>> {
    off_the_ui_thread(app, move |core| {
        core.available_calendars(AccountId(account_id))
    })
    .await
}

/// Returns once the Calendars are stored, before their First Syncs, which
/// the sidebar shows.
#[tauri::command]
async fn add_calendars(
    app: AppHandle,
    account_id: i64,
    urls: Vec<String>,
) -> CommandResult<Vec<Calendar>> {
    off_the_ui_thread(app, move |core| {
        core.add_calendars(AccountId(account_id), &urls)
    })
    .await
}

#[tauri::command]
async fn remove_account(app: AppHandle, id: i64) -> CommandResult<()> {
    off_the_ui_thread(app, move |core| core.remove_account(AccountId(id))).await
}

#[tauri::command]
fn list_calendars(core: State<Core>) -> CommandResult<Vec<Calendar>> {
    core.list_calendars().map_err(ErrorCode::from)
}

#[tauri::command]
fn sync_statuses(core: State<Core>) -> CommandResult<SyncStatuses> {
    core.sync_statuses().map_err(ErrorCode::from)
}

/// Tries to send every Unsent Change before quitting, for a few seconds,
/// and returns the Sync Statuses then (see [`Core::send_before_quit`]).
#[tauri::command]
async fn send_before_quit(app: AppHandle) -> CommandResult<SyncStatuses> {
    off_the_ui_thread(app, |core| core.send_before_quit()).await
}

/// Sync now, of the Account `account_id`, or of every server Account.
/// Returns at once; "Sync status changed" tells how it goes.
#[tauri::command]
fn sync_now(core: State<Core>, account_id: Option<i64>) {
    core.sync_now(account_id.map(AccountId));
}

/// "Send" on the paused Calendar `id`, for the numbers `shown` (see
/// [`Core::send_paused`]).
#[tauri::command]
async fn send_paused(
    app: AppHandle,
    id: i64,
    shown: ChangesToServer,
) -> CommandResult<Option<ChangesToServer>> {
    off_the_ui_thread(app, move |core| core.send_paused(CalendarId(id), shown)).await
}

#[tauri::command]
fn create_calendar(
    core: State<Core>,
    account_id: i64,
    name: String,
    colour: String,
) -> CommandResult<Calendar> {
    let colour = Colour::parse(&colour).map_err(ErrorCode::from)?;
    core.create_calendar(AccountId(account_id), &name, colour)
        .map_err(ErrorCode::from)
}

#[tauri::command]
fn rename_calendar(core: State<Core>, id: i64, name: String) -> CommandResult<()> {
    core.rename_calendar(CalendarId(id), &name)
        .map_err(ErrorCode::from)
}

#[tauri::command]
fn recolour_calendar(core: State<Core>, id: i64, colour: String) -> CommandResult<()> {
    let colour = Colour::parse(&colour).map_err(ErrorCode::from)?;
    core.recolour_calendar(CalendarId(id), colour)
        .map_err(ErrorCode::from)
}

#[tauri::command]
fn delete_calendar(core: State<Core>, id: i64) -> CommandResult<()> {
    core.delete_calendar(CalendarId(id))
        .map_err(ErrorCode::from)
}

#[tauri::command]
fn remove_calendar(core: State<Core>, id: i64) -> CommandResult<()> {
    core.remove_calendar(CalendarId(id))
        .map_err(ErrorCode::from)
}

#[tauri::command]
fn set_calendar_shown(core: State<Core>, id: i64, shown: bool) -> CommandResult<()> {
    core.set_calendar_shown(CalendarId(id), shown)
        .map_err(ErrorCode::from)
}

#[tauri::command]
fn set_calendar_read_only(core: State<Core>, id: i64, read_only: bool) -> CommandResult<()> {
    core.set_calendar_read_only(CalendarId(id), read_only)
        .map_err(ErrorCode::from)
}

#[tauri::command]
fn show_only_calendar(core: State<Core>, id: i64) -> CommandResult<()> {
    core.show_only_calendar(CalendarId(id))
        .map_err(ErrorCode::from)
}

#[tauri::command]
fn list_occurrences(
    core: State<Core>,
    from: NaiveDate,
    to: NaiveDate,
) -> CommandResult<Vec<Occurrence>> {
    core.occurrences(from, to).map_err(ErrorCode::from)
}

#[tauri::command]
fn occurrence_details(
    core: State<Core>,
    identity: OccurrenceIdentity,
) -> CommandResult<OccurrenceDetails> {
    core.occurrence_details(&identity).map_err(ErrorCode::from)
}

#[tauri::command]
fn is_read_current(core: State<Core>, reference: OccurrenceReference) -> CommandResult<bool> {
    core.is_read_current(&reference).map_err(ErrorCode::from)
}

#[tauri::command]
fn event_history(core: State<Core>, id: EventEntryId) -> CommandResult<Vec<EventHistoryLine>> {
    core.event_history(id).map_err(ErrorCode::from)
}

#[tauri::command]
fn create_event(core: State<Core>, draft: EventDraft) -> CommandResult<EventEntryId> {
    core.create_event(draft).map_err(ErrorCode::from)
}

#[tauri::command]
fn edit_event(
    core: State<Core>,
    reference: OccurrenceReference,
    draft: EventDraft,
) -> CommandResult<EventEntryId> {
    core.edit_event(&reference, draft).map_err(ErrorCode::from)
}

#[tauri::command]
fn reschedule_event(
    core: State<Core>,
    reference: OccurrenceReference,
    shown_times: ShownTimes,
) -> CommandResult<EventEntryId> {
    core.reschedule_event(&reference, shown_times)
        .map_err(ErrorCode::from)
}

#[tauri::command]
fn edit_occurrence(
    core: State<Core>,
    reference: OccurrenceReference,
    choice: ScopeChoice,
    draft: EventDraft,
) -> CommandResult<EventEntryId> {
    core.edit_occurrence(&reference, choice, draft)
        .map_err(ErrorCode::from)
}

#[tauri::command]
fn reschedule_occurrence(
    core: State<Core>,
    reference: OccurrenceReference,
    choice: ScopeChoice,
    shown_times: ShownTimes,
) -> CommandResult<EventEntryId> {
    core.reschedule_occurrence(&reference, choice, shown_times)
        .map_err(ErrorCode::from)
}

#[tauri::command]
fn exception_counts(
    core: State<Core>,
    reference: OccurrenceReference,
    draft: EventDraft,
) -> CommandResult<Option<ExceptionCounts>> {
    core.exception_counts(&reference, draft)
        .map_err(ErrorCode::from)
}

#[tauri::command]
fn reschedule_exception_counts(
    core: State<Core>,
    reference: OccurrenceReference,
    shown_times: ShownTimes,
) -> CommandResult<Option<ExceptionCounts>> {
    core.reschedule_exception_counts(&reference, shown_times)
        .map_err(ErrorCode::from)
}

#[tauri::command]
fn delete_event(core: State<Core>, reference: OccurrenceReference) -> CommandResult<()> {
    core.delete_event(&reference).map_err(ErrorCode::from)
}

#[tauri::command]
fn delete_occurrence(core: State<Core>, reference: OccurrenceReference) -> CommandResult<()> {
    core.delete_occurrence(&reference).map_err(ErrorCode::from)
}

/// Asks the user for an `.ics` or `.zip` file to import through the system's
/// file dialog (the portal's, where there is one) and reads it. Returns its
/// name, or `None` when the user cancels. `title` and `filter` are the
/// dialog's translated words.
#[tauri::command]
async fn pick_import_file(
    app: AppHandle,
    picked: State<'_, PickedImport>,
    title: String,
    filter: String,
) -> CommandResult<Option<String>> {
    let Some(path) = import_path(&app, title, filter)? else {
        return Ok(None);
    };
    let file = ImportFile::read(&path).map_err(ErrorCode::from)?;
    let name = file.name.clone();
    *picked.0.lock().unwrap() = Some(PickedFile {
        file,
        preview: None,
    });
    Ok(Some(name))
}

/// The file the user picks, `None` when they cancel. A pick that is no
/// local file, as a URL, is an `ImportUnreadable` naming it.
fn import_path(app: &AppHandle, title: String, filter: String) -> CommandResult<Option<PathBuf>> {
    // The agent's Xvfb session has no portal; a debug build takes the file
    // from the environment instead (see the run-freecal skill).
    #[cfg(debug_assertions)]
    if let Some(path) = std::env::var_os("FREECAL_IMPORT_FILE") {
        return Ok(Some(path.into()));
    }
    let mut dialog = app
        .dialog()
        .file()
        .set_title(title)
        .add_filter(filter, &["ics", "zip"]);
    if let Some(window) = main_window(app) {
        dialog = dialog.set_parent(&window);
    }
    let Some(picked) = dialog.blocking_pick_file() else {
        return Ok(None);
    };
    let file = picked.to_string();
    picked
        .into_path()
        .map(Some)
        .map_err(|_| ErrorCode::ImportUnreadable { file })
}

/// Previews importing the picked file into a Calendar, and keeps the preview
/// for [`run_import`].
#[tauri::command]
async fn preview_import(
    core: State<'_, Core>,
    picked: State<'_, PickedImport>,
    calendar_id: i64,
) -> CommandResult<ImportSummary> {
    let mut held = picked.0.lock().unwrap();
    let current = held.as_mut().ok_or(ErrorCode::NoFileToImport)?;
    let preview = core
        .preview_import(&current.file, CalendarId(calendar_id))
        .map_err(ErrorCode::from)?;
    let summary = preview.summary();
    current.preview = Some(preview);
    Ok(summary)
}

/// Imports the picked file into a Calendar, doing with the Events it already
/// has what `existing` says, and lets go of the file. The kept preview is
/// used when it is of that Calendar.
#[tauri::command]
async fn run_import(
    core: State<'_, Core>,
    picked: State<'_, PickedImport>,
    calendar_id: i64,
    existing: ExistingEvents,
) -> CommandResult<ImportOutcome> {
    let mut held = picked.0.lock().unwrap();
    let current = held.as_mut().ok_or(ErrorCode::NoFileToImport)?;
    let calendar_id = CalendarId(calendar_id);
    let preview = match current.preview.take() {
        Some(preview) if preview.calendar_id == calendar_id => preview,
        _ => core
            .preview_import(&current.file, calendar_id)
            .map_err(ErrorCode::from)?,
    };
    let outcome = core.run_import(&preview, existing);
    match outcome {
        Ok(_) => *held = None,
        // The error goes back to the window below; the preview is kept for
        // another try.
        Err(_) => current.preview = Some(preview),
    }
    outcome.map_err(ErrorCode::from)
}

/// Ctrl+Z: takes back the newest change of the user's own or redo not taken
/// back yet, or says why it is blocked.
#[tauri::command]
fn ctrl_z(core: State<Core>) -> CommandResult<UndoReply> {
    core.ctrl_z().map_err(ErrorCode::from)
}

/// Redo: takes back the newest Undo not taken back yet, or says why it is
/// blocked.
#[tauri::command]
fn redo(core: State<Core>) -> CommandResult<UndoReply> {
    core.redo().map_err(ErrorCode::from)
}

/// Lets go of the picked file without importing it.
#[tauri::command]
fn discard_import(picked: State<PickedImport>) {
    *picked.0.lock().unwrap() = None;
}

/// Opens a link from a description or location in the system browser. The scheme
/// is checked again here, so that the window can't open anything else even if
/// it asks to.
#[tauri::command]
fn open_link(app: AppHandle, url: String) -> CommandResult<()> {
    if !link_allowed(&url) {
        return Err(ErrorCode::LinkNotAllowed);
    }
    app.opener()
        .open_url(url, None::<&str>)
        .map_err(|_| ErrorCode::LinkNotOpened)
}

/// The app's name, FreeCal or FreeCal Dev (ADR 0005), for the About dialog.
#[tauri::command]
fn app_name(app: AppHandle) -> String {
    app.package_info().name.clone()
}

/// FreeCal's version, for the About dialog.
#[tauri::command]
fn version(app: AppHandle) -> String {
    app.package_info().version.to_string()
}

/// Shows the window, which starts hidden.
#[tauri::command]
fn show_window(app: AppHandle) -> CommandResult<()> {
    if show_main_window(&app) {
        Ok(())
    } else {
        Err(ErrorCode::WindowNotShown)
    }
}

/// Why FreeCal couldn't start, if it couldn't. The frontend asks before
/// anything else and then shows the startup error screen instead.
#[tauri::command]
fn startup_failure(app: AppHandle) -> Option<ErrorCode> {
    app.try_state::<StartupFailure>()
        .map(|failure| failure.0.clone())
}

/// The window shows the startup error screen although the core opened, as
/// when its first reads failed: closing it then quits FreeCal.
#[tauri::command]
fn window_failed_to_start(app: AppHandle) {
    app.state::<StartupFailed>().0.store(true, Ordering::SeqCst);
}

/// Ends FreeCal, also when it would otherwise keep running in the background.
#[tauri::command]
fn quit(app: AppHandle) {
    app.exit(0);
}

/// What closing the window, or Quit in the tray menu, does.
#[derive(Debug, PartialEq)]
enum Closing {
    /// The window goes and FreeCal keeps running in the background, in the
    /// tray (US-103).
    ToBackground,
    /// The frontend quits as Quit in the main menu does, trying to send the
    /// Unsent Changes first.
    AskToQuit,
    Quit,
}

/// What closing the window does: with background running on and a tray
/// there, FreeCal keeps running (US-103, US-106); otherwise it quits (US-104),
/// trying to send the Unsent Changes first when some wait. Logout and
/// shutdown quit at once and never wait for that (spec: "Quitting").
fn closing(
    session_ending: bool,
    run_in_background: bool,
    tray_present: impl FnOnce() -> bool,
    unsent_changes_wait: impl FnOnce() -> bool,
) -> Closing {
    if session_ending {
        Closing::Quit
    } else if run_in_background && tray_present() {
        Closing::ToBackground
    } else {
        quitting(false, unsent_changes_wait)
    }
}

/// (new term, code only) How FreeCal quits, as the tray's Quit asks and a
/// close that doesn't keep it running: through the window, which tries to
/// send the Unsent Changes first, when some wait, else at once. Always at once
/// where there is `no_window_to_ask`.
fn quitting(no_window_to_ask: bool, unsent_changes_wait: impl FnOnce() -> bool) -> Closing {
    if !no_window_to_ask && unsent_changes_wait() {
        Closing::AskToQuit
    } else {
        Closing::Quit
    }
}

/// Does what closing the window does. Runs on a thread of its own, since
/// the tray check asks the desktop.
fn close_main_window(app: &AppHandle) {
    let Some(core) = app.try_state::<Core>() else {
        return app.exit(0);
    };
    let closed = closing(
        app.state::<SessionEnding>().0.load(Ordering::SeqCst),
        runs_in_background(&core),
        || tray_present(app),
        || unsent_changes_wait(&core),
    );
    match closed {
        // The window is hidden rather than destroyed, so that it opens again
        // at once and as it was, open dialogs included (ADR 0016).
        Closing::ToBackground => {
            if let Some(window) = main_window(app)
                && let Err(error) = window.hide()
            {
                log::warn!("Couldn't hide the window: {error}");
            }
            set_window_open(app, false);
        }
        Closing::AskToQuit => ask_to_quit(app),
        Closing::Quit => app.exit(0),
    }
}

/// Whether there is a tray with FreeCal's icon in it.
fn tray_present(app: &AppHandle) -> bool {
    #[cfg(target_os = "linux")]
    let desktop_tray = desktop_watch::tray_present();
    // Other systems are for later.
    #[cfg(not(target_os = "linux"))]
    let desktop_tray = false;
    desktop_tray && app.tray_by_id(AppId::of(app.config()).as_str()).is_some()
}

/// Whether some Unsent Changes wait. When they can't be counted, none do,
/// and FreeCal quits without trying to send them; that is logged, and they
/// stay in the Local Store for the next start, which tries to send them
/// unless the Mass-Change Guard holds them back.
fn unsent_changes_wait(core: &Core) -> bool {
    match core.sync_statuses() {
        Ok(statuses) => statuses
            .accounts
            .iter()
            .any(|account| account.report.unsent_changes > 0),
        Err(error) => {
            log::warn!(
                "Couldn't count the Unsent Changes, so quitting doesn't wait for them: {error}"
            );
            false
        }
    }
}

/// Does what the user picked in the tray menu.
fn on_tray_choice(app: &AppHandle, choice: tray::TrayChoice) {
    match choice {
        tray::TrayChoice::OpenFreeCal => open_main_window(app),
        // As the window's Sync now for all. The icon is only there with a
        // Core: a failed start shows none.
        tray::TrayChoice::SyncNow => app.state::<Core>().sync_now(None),
        // On a thread of its own, since counting the Unsent Changes waits
        // for a sync that writes.
        tray::TrayChoice::Quit => {
            let app = app.clone();
            std::thread::spawn(move || quit_from_tray(&app));
        }
    }
}

/// (new term, code only) Quit in the tray menu (spec: "Quitting"): with Unsent
/// Changes waiting, as Quit in the main menu, in the window, which comes to the
/// front for it at once, also from the background; with none, FreeCal quits and
/// a hidden window stays hidden. Where the window can't be shown, FreeCal quits
/// at once, as the user asked, rather than ask in a window nobody sees: the
/// Unsent Changes stay in the Local Store (ADR 0021).
fn quit_from_tray(app: &AppHandle) {
    let no_window_to_ask =
        app.state::<StartupFailed>().0.load(Ordering::SeqCst) || main_window(app).is_none();
    match quitting(no_window_to_ask, || {
        unsent_changes_wait(&app.state::<Core>())
    }) {
        Closing::AskToQuit if show_main_window(app) => {
            open_main_window(app);
            ask_to_quit(app);
        }
        Closing::AskToQuit | Closing::Quit | Closing::ToBackground => app.exit(0),
    }
}

/// Brings the window to the front, showing it again when FreeCal runs in
/// the background.
fn open_main_window(app: &AppHandle) {
    #[cfg(target_os = "linux")]
    bring_to_front(app, None);
    #[cfg(not(target_os = "linux"))]
    show_main_window(app);
}

/// Has the frontend quit as Quit in the main menu does, trying to send the
/// Unsent Changes first. Where the window can't be asked, FreeCal quits at
/// once, as the user asked: the Unsent Changes stay in the Local Store
/// for the next start, which tries to send them.
fn ask_to_quit(app: &AppHandle) {
    if let Err(error) = app.emit_to(MAIN_WINDOW, QUIT_ASKED_EVENT, ()) {
        log::warn!("Couldn't ask the window to quit, quitting at once: {error}");
        app.exit(0);
    }
}

/// Shows the window after [`SHOW_WINDOW_FALLBACK`], should the frontend
/// never get that far.
fn show_main_window_later(app: &AppHandle) {
    let handle = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(SHOW_WINDOW_FALLBACK);
        if !handle.state::<WindowShown>().0.load(Ordering::SeqCst) {
            show_main_window(&handle);
        }
    });
}

/// The window, which `tauri.conf.json` makes at startup and closing only
/// hides. None is a bug, logged at `error`; the caller then goes on without.
fn main_window(app: &AppHandle) -> Option<tauri::WebviewWindow> {
    let window = app.get_webview_window(MAIN_WINDOW);
    if window.is_none() {
        log::error!("The window is missing");
    }
    window
}

/// Shows the window, writing a Log line with the cause where that fails,
/// so that each caller only decides whether to pass the failure on: false
/// then.
fn show_main_window(app: &AppHandle) -> bool {
    let show = || -> tauri::Result<()> {
        match main_window(app) {
            Some(window) if !window.is_visible()? => {
                window.show()?;
                set_window_open(app, true);
                window.set_focus()
            }
            _ => Ok(()),
        }
    };
    let shown = show();
    if let Err(error) = &shown {
        log::warn!("Couldn't show the window: {error}");
    }
    shown.is_ok()
}

/// Tells the Sync Scheduler that the window is shown or hidden, so that it
/// polls less often while FreeCal runs in the background. Every path that
/// shows the window comes through here, so it also records [`WindowShown`].
fn set_window_open(app: &AppHandle, open: bool) {
    if open {
        app.state::<WindowShown>().0.store(true, Ordering::SeqCst);
    }
    if let Some(core) = app.try_state::<Core>() {
        core.set_window_open(open);
    }
}

/// Brings the window to the front, for a second launch or the tray, and
/// shows it again when FreeCal runs in the background. A second launch's
/// activation token is what lets the compositor raise the window; without
/// it KWin on Wayland only marks FreeCal in the taskbar.
#[cfg(target_os = "linux")]
fn bring_to_front(app: &AppHandle, activation_token: Option<String>) {
    use gtk::prelude::*;

    let Some(window) = main_window(app) else {
        return;
    };
    set_window_open(app, true);
    // GTK only works on the main thread.
    let brought = app.run_on_main_thread(move || {
        let window = match window.gtk_window() {
            Ok(window) => window,
            Err(error) => return log::warn!("Couldn't bring the window to the front: {error}"),
        };
        if let Some(token) = activation_token {
            set_activation_token(&window, &token);
        }
        window.deiconify();
        // Shows the window if needed, and on Wayland activates it with the token.
        window.present_with_time(gtk::gdk::ffi::GDK_CURRENT_TIME as u32);
    });
    if let Err(error) = brought {
        log::warn!("Couldn't bring the window to the front: {error}");
    }
}

/// Makes the window's next activation use `token`: through xdg-activation on
/// Wayland, as a startup notification ID on X11.
#[cfg(target_os = "linux")]
fn set_activation_token(window: &gtk::ApplicationWindow, token: &str) {
    use gtk::glib::translate::ToGlibPtr;
    use gtk::prelude::*;

    let display = WidgetExt::display(window);
    if display.type_().name() == "GdkWaylandDisplay" {
        // The window is then shown without the token, as for a launch
        // without one.
        let Ok(token) = std::ffi::CString::new(token) else {
            return log::warn!("Couldn't use a second launch's activation token: it holds a NUL");
        };
        // SAFETY: `display` is a live GdkWaylandDisplay, checked above, and
        // GDK copies the token.
        unsafe {
            gdk_wayland_sys::gdk_wayland_display_set_startup_notification_id(
                ToGlibPtr::<*mut gtk::gdk::ffi::GdkDisplay>::to_glib_none(&display)
                    .0
                    .cast(),
                token.as_ptr(),
            );
        }
    } else {
        window.set_startup_id(token);
    }
}

/// Hands this launch to the FreeCal running in the session and exits,
/// or becomes the one later launches hand off to. Without a session bus
/// FreeCal still starts: the core's lock still keeps two FreeCals from
/// opening one Local Store.
#[cfg(target_os = "linux")]
fn hand_off_or_serve(app: &tauri::App) {
    let handle = app.handle().clone();
    // Files to open among the arguments are ticket 30's.
    let claimed = handoff::claim(
        AppId::of(app.config()).as_str(),
        &handoff::Launch::current(),
        move |launch| bring_to_front(&handle, launch.activation_token),
    );
    match claimed {
        Ok(handoff::Claim::Running(connection)) => {
            app.manage(connection);
        }
        Ok(handoff::Claim::HandedOff) => {
            app.cleanup_before_exit();
            std::process::exit(0);
        }
        Err(error) => log::warn!("Couldn't take over from a second launch: {error}"),
    }
}

/// Runs the syncs the core's Sync Scheduler finds due, on a thread of its
/// own, and tells it about the network and waking from sleep.
fn run_scheduled_syncs(app: &AppHandle) {
    let handle = app.clone();
    std::thread::spawn(move || {
        let core = handle.state::<Core>();
        loop {
            core.run_scheduled_syncs();
            core.wait_for_sync_request(SYNC_CHECK_PERIOD);
        }
    });
    #[cfg(target_os = "linux")]
    {
        let handle = app.clone();
        desktop_watch::watch_session_end(move |ending| {
            handle
                .state::<SessionEnding>()
                .0
                .store(ending, Ordering::SeqCst)
        });
        let handle = app.clone();
        desktop_watch::watch_network(move |available| {
            handle.state::<Core>().set_network_available(available)
        });
        let handle = app.clone();
        desktop_watch::watch_wake(move || handle.state::<Core>().trigger_sync(SyncTrigger::Woke));
    }
}

/// The most the Log file grows to before it starts again, the old one gone.
const MAX_LOG_SIZE: u128 = 1_000_000;

/// Writes the Log, the `log` lines of the core and the shell at every Log Level
/// (ADR 0021), to a file in
/// the operating system's log directory, e.g.
/// `~/.local/share/<app ID>/logs/<app name>.log` on Linux or
/// `~/Library/Logs/<app ID>` on macOS. The window gets no
/// permission to write it.
fn log_plugin<R: tauri::Runtime>() -> tauri::plugin::TauriPlugin<R> {
    use tauri_plugin_log::{Builder, RotationStrategy, Target, TargetKind, log::LevelFilter};
    Builder::new()
        .targets([Target::new(TargetKind::LogDir { file_name: None })])
        .level(LevelFilter::Off)
        // Every Log Level FreeCal writes (ADR 0021).
        .level_for("freecal_core", LevelFilter::Info)
        .level_for("freecal", LevelFilter::Info)
        .max_file_size(MAX_LOG_SIZE)
        .rotation_strategy(RotationStrategy::KeepOne)
        .build()
}

/// Writes each panic to the Log at `error`, from the core's threads and the
/// shell's, before the default hook prints it to stderr: a desktop user never
/// sees stderr (ADR 0021). Panics before the Log plugin starts reach stderr
/// only. Then it ends the process: every panic stops FreeCal, a Local Store
/// Malfunction among them, so that nothing goes on from a state that went
/// wrong, and a panicking thread can't leave the Local Store's connection
/// locked (ADR 0021, case 1).
fn log_panics() {
    let default = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        log::error!(
            "{}",
            freecal_core::panic_line(info.payload(), info.location())
        );
        log::logger().flush();
        default(info);
        std::process::abort();
    }));
}

fn main() {
    log_panics();
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(log_plugin())
        .manage(PickedImport::default())
        .manage(SessionEnding::default())
        .manage(StartupFailed::default())
        .manage(WindowShown::default())
        .setup(|app| {
            // The XDG data directory, e.g.
            // ~/.local/share/<app ID> (ADR 0004, 0006).
            let data_dir = app.path().app_data_dir()?;
            // Before the core opens, so that a second launch hands off
            // rather than failing with `LocalStoreInUse`.
            #[cfg(target_os = "linux")]
            hand_off_or_serve(app);
            // FreeCal or FreeCal Dev, as the rest of the desktop shows it.
            let app_name = app.package_info().name.clone();
            if let Some(window) = main_window(app.handle()) {
                window.set_title(&app_name)?;
            }
            let keyring = keyring::system(&AppId::of(app.config()), &app_name);
            let signals = Arc::new(ForwardToFrontend(app.handle().clone()));
            match Core::open(&data_dir, Arc::new(SystemClock), signals, keyring) {
                Ok(core) => {
                    app.manage(core);
                    let handle = app.handle().clone();
                    std::thread::spawn(move || {
                        loop {
                            std::thread::sleep(DATE_CHECK_PERIOD);
                            handle.state::<Core>().check_date();
                        }
                    });
                    run_scheduled_syncs(app.handle());
                    // Without its icon, closing the window quits.
                    show_tray_icon(app.handle(), runs_in_background(&app.state::<Core>()));
                    // A tray that comes up later, as at a start at login,
                    // gets the icon then.
                    #[cfg(target_os = "linux")]
                    {
                        let handle = app.handle().clone();
                        desktop_watch::watch_tray(move || {
                            show_tray_icon(&handle, runs_in_background(&handle.state::<Core>()));
                        });
                    }
                }
                Err(error) => {
                    eprintln!("FreeCal could not open its Local Store: {error}");
                    app.manage(StartupFailure(error.code()));
                    app.state::<StartupFailed>().0.store(true, Ordering::SeqCst);
                }
            }
            show_main_window_later(app.handle());
            Ok(())
        })
        .on_window_event(|window, event| match event {
            // Closing the startup error screen quits FreeCal, which has
            // nothing to keep running for.
            WindowEvent::CloseRequested { .. }
                if window.state::<StartupFailed>().0.load(Ordering::SeqCst) =>
            {
                window.app_handle().exit(0);
            }
            // The close decides between running on in the background and
            // quitting (`closing`), off the UI thread.
            WindowEvent::CloseRequested { api, .. } => {
                api.prevent_close();
                let app = window.app_handle().clone();
                std::thread::spawn(move || close_main_window(&app));
            }
            WindowEvent::Focused(true) => {
                if let Some(core) = window.try_state::<Core>() {
                    core.trigger_sync(SyncTrigger::WindowFocused);
                }
            }
            _ => {}
        })
        .invoke_handler(tauri::generate_handler![
            today,
            last_used_view,
            set_last_used_view,
            sidebar,
            set_sidebar,
            settings,
            update_settings,
            list_accounts,
            add_caldav_account,
            available_calendars,
            add_calendars,
            remove_account,
            list_calendars,
            sync_statuses,
            send_before_quit,
            sync_now,
            send_paused,
            create_calendar,
            rename_calendar,
            recolour_calendar,
            delete_calendar,
            remove_calendar,
            set_calendar_shown,
            set_calendar_read_only,
            show_only_calendar,
            list_occurrences,
            occurrence_details,
            event_history,
            create_event,
            edit_event,
            reschedule_event,
            is_read_current,
            edit_occurrence,
            reschedule_occurrence,
            exception_counts,
            reschedule_exception_counts,
            delete_event,
            delete_occurrence,
            pick_import_file,
            preview_import,
            run_import,
            discard_import,
            ctrl_z,
            redo,
            open_link,
            app_name,
            version,
            show_window,
            startup_failure,
            window_failed_to_start,
            log_window_failure,
            quit,
        ])
        .build(tauri::generate_context!())
        .expect("FreeCal failed to start")
        .run(|_, event| {
            // The window closing never ends FreeCal by itself: the close
            // decides (`close_main_window`), and quitting goes through
            // `exit`, which gives a code.
            if let tauri::RunEvent::ExitRequested {
                code: None, api, ..
            } = event
            {
                api.prevent_exit();
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Writes every record to stderr, standing in for the Log plugin in
    /// the child process of `a_panic_ends_the_process_after_its_log_line`.
    struct StderrLog;

    impl log::Log for StderrLog {
        fn enabled(&self, _: &log::Metadata) -> bool {
            true
        }

        fn log(&self, record: &log::Record) {
            eprintln!("LOG {} {}", record.level(), record.args());
        }

        fn flush(&self) {}
    }

    /// Set in the child process, which panics rather than testing.
    const PANIC_CHILD: &str = "FREECAL_TEST_PANIC_CHILD";

    #[test]
    fn a_panic_ends_the_process_after_its_log_line() {
        if std::env::var_os(PANIC_CHILD).is_some() {
            log::set_logger(&StderrLog).expect("no logger is set in the child");
            log::set_max_level(log::LevelFilter::Info);
            log_panics();
            // A thread other than the main one, as the core's: its panic
            // alone would end only that thread.
            let joined = std::thread::spawn(|| panic!("a step that can't fail failed")).join();
            // Never reached: the hook ended the process.
            eprintln!("STILL RUNNING after {joined:?}");
            std::process::exit(0);
        }
        let child = std::process::Command::new(std::env::current_exe().expect("the test binary"))
            .args([
                "--exact",
                "tests::a_panic_ends_the_process_after_its_log_line",
                "--nocapture",
                "--test-threads=1",
            ])
            .env(PANIC_CHILD, "1")
            .output()
            .expect("the child runs");
        let stderr = String::from_utf8_lossy(&child.stderr);
        assert!(!child.status.success(), "{stderr}");
        #[cfg(unix)]
        {
            use std::os::unix::process::ExitStatusExt;
            // `SIGABRT`, which `std::process::abort` raises.
            assert_eq!(child.status.signal(), Some(6), "{stderr}");
        }
        assert!(
            stderr.contains("LOG ERROR") && stderr.contains("a step that can't fail failed"),
            "{stderr}"
        );
        assert!(!stderr.contains("STILL RUNNING"), "{stderr}");
    }

    /// What closing does with background running `on`, and whether a tray
    /// exists and Unsent Changes wait.
    fn closing_with(on: bool, tray: bool, unsent: bool) -> Closing {
        closing(false, on, || tray, || unsent)
    }

    #[test]
    fn with_a_tray_closing_keeps_freecal_running_in_the_background() {
        assert_eq!(closing_with(true, true, false), Closing::ToBackground);
        // The Unsent Changes are sent from the background.
        assert_eq!(closing_with(true, true, true), Closing::ToBackground);
    }

    #[test]
    fn without_a_tray_closing_quits() {
        assert_eq!(closing_with(true, false, false), Closing::Quit);
        assert_eq!(closing_with(true, false, true), Closing::AskToQuit);
    }

    #[test]
    fn with_background_running_off_closing_quits_without_asking_for_a_tray() {
        let closed = closing(false, false, || panic!("asked for a tray"), || false);

        assert_eq!(closed, Closing::Quit);
        assert_eq!(closing_with(false, true, true), Closing::AskToQuit);
    }

    #[test]
    fn the_trays_quit_goes_through_the_window_only_with_unsent_changes() {
        assert_eq!(quitting(false, || true), Closing::AskToQuit);
        assert_eq!(quitting(false, || false), Closing::Quit);
    }

    #[test]
    fn with_no_window_to_ask_the_trays_quit_quits_at_once() {
        let quit = quitting(true, || panic!("counted the Unsent Changes"));

        assert_eq!(quit, Closing::Quit);
    }

    #[test]
    fn as_the_session_ends_closing_quits_at_once() {
        let closed = closing(
            true,
            true,
            || panic!("asked for a tray"),
            || panic!("counted the Unsent Changes"),
        );

        assert_eq!(closed, Closing::Quit);
    }
}
