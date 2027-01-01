//! FreeCal's core: all domain logic behind one application interface, [`Core`].
//!
//! The frontend talks only to [`Core`]. Besides answering requests, the core
//! pushes [`Signal`]s to a [`SignalSink`].

// Test code may read a stored value directly; the library reads it through
// `stored` (`store/sql/mod.rs`), which `core/clippy.toml` enforces.
#![cfg_attr(test, allow(clippy::disallowed_methods))]

mod account;
mod caldav;
mod calendar;
mod clock;
mod comparison;
mod error;
mod event;
mod guests;
#[expect(clippy::disallowed_types, reason = "names Entry Versions by row ID")]
mod history;
mod ical;
mod import;
mod keyring;
mod logged;
mod mass_change_guard;
mod read_only;
mod remote;
mod settings;
mod sidebar;
mod signal;
#[expect(clippy::disallowed_types, reason = "names Entry Versions by row ID")]
mod store;
mod structured_text;
mod sync;
mod sync_scheduler;
mod sync_status;
#[cfg(test)]
mod typescript;
mod unimplemented;
mod view;

use std::collections::BTreeSet;
use std::fs::{File, TryLockError};
use std::path::Path;

use chrono::{NaiveDate, TimeDelta};
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

pub use account::{Account, AccountId, AddedAccount, CalDavLogin, Provider, ServerLogin};
pub use caldav::FETCH_PAGE;
pub use calendar::{AvailableCalendar, Calendar, CalendarId, Colour};
pub use clock::{Clock, SystemClock};
pub use error::{CoreError, ErrorCode, Meanwhile};
pub use event::{
    Apart, EventDraft, EventTimes, ExceptionCounts, Frequency, Occurrence, OccurrenceDetails,
    OccurrenceIdentity, OccurrenceKind, OccurrenceReference, RecurrenceId, Repeat, RepeatEnd,
    Scope, ScopeChoice, ScopeExceptions, ShownTimes, TakenFields, UnsentChange, WiderChoice,
};
pub use history::{
    BlockedReason, ChangedIn, EventHistoryChange, EventHistoryLine, FieldGroupChange, NamedChange,
    ScheduleShown, ShownGroup, SnapshotId, SnapshotOrigin, UndoReply, Undone, UserAction,
};
pub use import::{
    ExistingEvents, ImportFile, ImportOutcome, ImportPreview, ImportSummary, ImportedEvent,
    MAX_IMPORT_ENTRIES, MAX_IMPORT_SIZE, PinnedZone,
};
pub use keyring::{Keyring, KeyringError};
use logged::WindowLogLines;
pub use logged::{panic_line, panic_text};
pub use mass_change_guard::ChangesToServer;
pub use settings::{Appearance, Settings, SettingsUpdate};
pub use sidebar::SidebarState;
pub use signal::{Signal, SignalSink};
pub use structured_text::{Piece, StructuredText, link_allowed};
pub use sync::SendFailure;
pub use sync_scheduler::SyncTrigger;
pub use sync_status::{
    AccountSyncStatus, CalendarSyncStatus, FinishedSync, OverallState, OverallStatus, StartedBy,
    SyncOutcome, SyncStatus, SyncStatusReport, SyncStatuses,
};
pub use view::View;

use calendar::calendar_name;
use event::{Edit, Handed, Opened};
use history::{SnapshotRead, SnapshotWriter};
use ical::read::PinningZones;
use remote::Remote;
use store::{DatabaseTransaction, Store};
pub use store::{EventEntryId, StoreCheckViolation, check_local_store};
use sync::{SyncActivity, SyncStart};
use sync_scheduler::SyncScheduler;
use sync_status::{RunningSync, RunningSyncs, SyncStatusKeeper};

pub type Result<T> = std::result::Result<T, CoreError>;

/// How long quitting tries to send the Unsent Changes, at most (spec:
/// "Quitting": "for a few seconds").
const SENDING_BEFORE_QUIT: TimeDelta = TimeDelta::seconds(5);

/// How often [`Core::send_before_quit`] looks at the clock while it waits,
/// in real time, so that a test's clock can end the wait.
const QUIT_CLOCK_CHECK: Duration = Duration::from_millis(50);

/// The core application interface.
pub struct Core {
    /// Held for the lifetime of `Core`, so that only one running FreeCal
    /// opens the Local Store (ADR 0005). The OS releases it when the process
    /// ends, even after a crash.
    _lock: File,
    store: Mutex<Store>,
    clock: Arc<dyn Clock>,
    signals: Arc<dyn SignalSink>,
    keyring: Arc<dyn Keyring>,
    /// The local date as [`Core::check_date`] last saw it.
    date: Mutex<NaiveDate>,
    /// The Running Syncs, which only the Sync Status Keeper locks (see
    /// [`Core::sync_status`]).
    running_syncs: RunningSyncs,
    /// The Calendars whose sync activity runs now.
    sync_activities: sync::SyncActivities,
    /// When to sync. Never locked together with the Store lock.
    scheduler: Mutex<SyncScheduler>,
    /// Wakes [`Core::wait_for_sync_request`] when a sync is asked for.
    sync_requested: Condvar,
    /// Wakes [`Core::send_before_quit`] when the syncs due finished running.
    syncs_ran: Condvar,
    /// The Log lines the window wrote in this run ([`Core::log_window_failure`]).
    window_log_lines: WindowLogLines,
}

impl Core {
    /// Opens the Local Store in `data_dir`, creating it on first launch.
    /// Refuses with [`CoreError::LocalStoreInUse`] while another running
    /// FreeCal has it open.
    pub fn open(
        data_dir: &Path,
        clock: Arc<dyn Clock>,
        signals: Arc<dyn SignalSink>,
        keyring: Arc<dyn Keyring>,
    ) -> Result<Self> {
        std::fs::create_dir_all(data_dir)?;
        let lock = lock_local_store(data_dir)?;
        let store = Store::open(&data_dir.join(store::FILE_NAME))?;
        let date = Mutex::new(clock.now().date_naive());
        Ok(Self {
            _lock: lock,
            store: Mutex::new(store),
            clock,
            signals,
            keyring,
            date,
            running_syncs: RunningSyncs::default(),
            sync_activities: sync::SyncActivities::default(),
            scheduler: Mutex::new(SyncScheduler::default()),
            sync_requested: Condvar::new(),
            syncs_ran: Condvar::new(),
            window_log_lines: WindowLogLines::default(),
        })
    }

    /// Writes a `warn` Log line for the window, which can't write the Log
    /// itself: a failure of the window's that FreeCal went on from, `text`
    /// saying what failed (ADR 0021, "The window's Log lines"). The window
    /// writes at most 100 lines in a run of FreeCal.
    pub fn log_window_failure(&self, text: &str) {
        if let Some(line) = self.window_log_lines.next(text) {
            log::warn!("{line}");
        }
    }

    /// The current local date, on which the views open.
    pub fn today(&self) -> NaiveDate {
        self.clock.now().date_naive()
    }

    /// Sends "Date changed" when the local date differs from the one last
    /// seen. The shell calls this every few seconds, which notices midnight
    /// and also waking up on a new day, when timers set for midnight would
    /// have slept through it.
    pub fn check_date(&self) {
        let today = self.today();
        let changed = {
            let mut seen = self.date.lock().unwrap();
            std::mem::replace(&mut *seen, today) != today
        };
        if changed {
            self.signals.send(Signal::DateChanged { date: today });
        }
    }

    /// The view FreeCal opens in: month on first launch, then the last-used one.
    pub fn last_used_view(&self) -> Result<View> {
        self.store().last_used_view()
    }

    pub fn set_last_used_view(&self, view: View) -> Result<()> {
        self.store()
            .write(|database_transaction| database_transaction.set_last_used_view(view))
    }

    /// The sidebar as it was left: on first launch shown at the default width.
    pub fn sidebar(&self) -> Result<SidebarState> {
        self.store().sidebar()
    }

    pub fn set_sidebar(&self, sidebar: SidebarState) -> Result<()> {
        self.store()
            .write(|database_transaction| database_transaction.set_sidebar(sidebar))
    }

    pub fn settings(&self) -> Result<Settings> {
        self.store().settings()
    }

    /// Changes the settings `update` gives and keeps the others. Returns the
    /// settings as they are now.
    pub fn update_settings(&self, update: SettingsUpdate) -> Result<Settings> {
        let store = self.store();
        store.write(|database_transaction| {
            if let Some(appearance) = update.appearance {
                database_transaction.set_appearance(appearance)?;
            }
            if let Some(on) = update.run_in_background {
                database_transaction.set_run_in_background(on)?;
            }
            if let Some(on) = update.start_at_login {
                database_transaction.set_start_at_login(on)?;
            }
            Ok(())
        })?;
        store.settings()
    }

    pub fn list_accounts(&self) -> Result<Vec<Account>> {
        self.store().list_accounts()
    }

    /// Adds a CalDAV Account once its server accepts the username and
    /// password, which go into the keyring, and returns it with the
    /// Calendars its server offers. Stores nothing when the server or the
    /// keyring fails.
    pub fn add_caldav_account(&self, login: &CalDavLogin) -> Result<AddedAccount> {
        let client = caldav::Client::new(login)?;
        let discovered = client.discover()?;
        let own_addresses =
            guests::caldav_own_addresses(&discovered.user_addresses, &login.username);
        let server = ServerLogin {
            url: client.url().to_string(),
            username: login.username.clone(),
        };
        let key = uuid::Uuid::new_v4().to_string();
        let label = format!(
            "{} on {}",
            login.username,
            client.url().host_str().unwrap_or_default()
        );
        self.keyring
            .store(&key, &label, &login.password)
            .map_err(CoreError::KeyringUnavailable)?;
        let added = self.store().write(|database_transaction| {
            database_transaction.insert_server_account(
                Provider::CalDav,
                &server,
                &key,
                &own_addresses,
            )
        });
        if added.is_err()
            && let Err(error) = self.keyring.delete(&key)
        {
            // The Account failed already, which the caller reports; only
            // the login left behind is FreeCal's to note.
            log::warn!("Couldn't delete the login of an Account that failed to be added: {error}");
        }
        let account = added?;
        self.signals.send(Signal::CalendarsChanged);
        Ok(AddedAccount {
            account,
            available: discovered.calendars,
        })
    }

    /// The Available Calendars of a server Account, fetched from its server
    /// each time: those it offers that aren't added yet. None for the Local
    /// Account. Stores nothing.
    pub fn available_calendars(&self, id: AccountId) -> Result<Vec<AvailableCalendar>> {
        let mut offered = self.offered_calendars(id)?;
        let added = self.store().calendar_urls(id)?;
        offered.retain(|calendar| !added.contains(&calendar.url));
        Ok(offered)
    }

    /// Adds Available Calendars of a server Account, named by their `url`,
    /// as its Calendars, all or none. Their names and colours are the
    /// server's as it offers them now.
    ///
    /// They are stored empty and it returns at once: "Calendars changed" and
    /// their Sync Statuses are sent, and the Sync Scheduler is asked for their
    /// First Syncs, as the user's (ADR 0023, "Calendars"). How those go is the
    /// Calendars' Sync Status.
    pub fn add_calendars(&self, account_id: AccountId, urls: &[String]) -> Result<Vec<Calendar>> {
        let offered = self.offered_calendars(account_id)?;
        let added = {
            let store = self.store();
            // Added already, or earlier in `urls`.
            let mut taken = store.calendar_urls(account_id)?;
            store.write(|database_transaction| {
                urls.iter()
                    .map(|url| {
                        let available = offered.iter().find(|calendar| &calendar.url == url);
                        match available {
                            Some(available) if taken.insert(url.clone()) => {
                                database_transaction.insert_server_calendar(account_id, available)
                            }
                            _ => Err(CoreError::CalendarNotAvailable(url.clone())),
                        }
                    })
                    .collect::<Result<Vec<_>>>()
            })?
        };
        self.signals.send(Signal::CalendarsChanged);
        let ids: Vec<CalendarId> = added.iter().map(|calendar| calendar.id).collect();
        self.sync_status().calendars_added(&ids);
        self.ask_for_sync(|scheduler| {
            for id in ids {
                scheduler.ask_calendar(account_id, id, StartedBy::User);
            }
        });
        Ok(added)
    }

    /// Syncs a server Account on demand: each Calendar's Unsent Changes are
    /// sent first (see [`Core::sync_calendar`]), then each Calendar gets what
    /// changed on its server since its last sync, fetching only that where the
    /// server can tell (see [`Remote::changes`]). Each Calendar's Incoming Sync
    /// is one Snapshot of the origin Incoming Sync, in Read-only Calendars too,
    /// and sends one "Occurrences changed" once committed; an Incoming Sync
    /// that changes nothing makes no Snapshot. Sending makes one before it
    /// where the server stored another form of what it was sent. A Calendar
    /// that hasn't finished a sync gets its First Sync, a Full Fetch. A
    /// Calendar syncing now is synced again once that sync ended; one removed
    /// meanwhile is left out.
    ///
    /// The Account's Sync Status and each Calendar's say Syncing while they
    /// sync, started by `started_by`, and then how it ended, with "Sync status
    /// changed" each time. A failure about the whole Account (see
    /// [`sync_status::about_account`]) makes the Account Offline, when its
    /// server couldn't be reached at the network level, or gives it a Sync
    /// Error, and stops the sync: the Calendars not synced yet keep their
    /// Sync Status. Any other failure is a Sync Error of the Calendar whose
    /// sync it stopped, and the other Calendars still sync. The first error
    /// is returned. Returns each Calendar synced. None for the Local
    /// Account, which has no Sync Status.
    ///
    /// A Calendar whose Outgoing Sync the Mass-Change Guard holds back is
    /// Paused, which is no failure; its Incoming Sync runs as ever. Where that
    /// fails, its Sync Error keeps what is held back.
    ///
    /// A sync the user starts looks for permissions the server granted
    /// again, as [`sync::sync_calendar`] says.
    pub fn sync_account(&self, id: AccountId, started_by: StartedBy) -> Result<Vec<CalendarId>> {
        let start = SyncStart {
            started_by,
            at_launch: false,
            approved: None,
        };
        let synced = self.sync_account_calendars(id, None, start)?;
        Ok(synced.into_iter().map(|(id, _)| id).collect())
    }

    /// "Send" on the Calendar `id`, which the Mass-Change Guard pauses, in the
    /// dialog that showed the user the numbers `shown`: syncs it, started by
    /// the user, and returns once that ended. Its one Outgoing Sync sends what
    /// differs at that moment, unless that is past the thresholds and would
    /// change or delete more on the server than `shown` says: then it sends
    /// nothing and the Calendar stays Paused, with its new numbers returned.
    /// None is returned otherwise, whatever a later sync holds back by then. The
    /// next Outgoing Sync is checked again, as nothing stores the user's choice.
    /// A failure of the sync is its Sync Status too, as [`Core::sync_account`]
    /// says. Refused with [`CoreError::CalendarNotPaused`] on a Calendar that
    /// isn't paused, or no longer once the syncs running before it ended, and
    /// then sends nothing.
    pub fn send_paused(
        &self,
        id: CalendarId,
        shown: ChangesToServer,
    ) -> Result<Option<ChangesToServer>> {
        let account_id = self.sync_status().account_of_paused(id)?;
        let start = SyncStart {
            started_by: StartedBy::User,
            at_launch: false,
            approved: Some(shown),
        };
        let synced = self.sync_account_calendars(account_id, Some(&BTreeSet::from([id])), start)?;
        // At most the one Calendar: none where it was removed meanwhile.
        Ok(synced.into_iter().find_map(|(_, held_back)| held_back))
    }

    /// [`Core::sync_account`] for only the Calendars `only` of the Account, or
    /// all of them when none is given, started as `start` says. A sync the user
    /// starts and the launch sync look for permissions granted again (ticket
    /// 130). The Account's Sync Status says Syncing while they sync, and ends
    /// as for a sync of all of them. Returns each Calendar synced, with what
    /// the Mass-Change Guard held back of it in this sync.
    fn sync_account_calendars(
        &self,
        id: AccountId,
        only: Option<&BTreeSet<CalendarId>>,
        start: SyncStart,
    ) -> Result<Vec<(CalendarId, Option<ChangesToServer>)>> {
        let account = self.store().find_account(id)?;
        if account.ok_or(CoreError::AccountNotFound(id))?.provider == Provider::Local {
            return Ok(Vec::new());
        }
        let account_sync = self.sync_status().start_account(id, start.started_by);
        let to_sync = self.remote(id).and_then(|remote| {
            let calendars = self.store().server_calendars(id)?;
            Ok(remote.map(|remote| (remote, calendars)))
        });
        match to_sync {
            Ok(Some((remote, calendars))) => self.sync_calendars(
                id,
                account_sync,
                start,
                remote.as_ref(),
                calendars
                    .into_iter()
                    .filter(|calendar_id| only.is_none_or(|only| only.contains(calendar_id)))
                    .collect(),
            ),
            // No server to sync with, or a failure about the Account before
            // any Calendar.
            other => account_sync.end(other.map(|_| None)).map(|_| Vec::new()),
        }
    }

    /// Syncs the Calendars `calendars` of the server Account `id`, in order,
    /// through its server `remote`, in the Account's Running Sync
    /// `account_sync`, started as `start` says, and ends that. A Calendar
    /// syncing now is synced again once that sync ended, its Sync Record kept:
    /// whether it is paused is read from that. A failure about the whole
    /// Account stops it: the Calendars it didn't reach keep their Sync Status
    /// as it was before, and the next sync reaches them. Each Calendar's sync
    /// and the Account's end as [`Core::sync_account`] says; the first error is
    /// returned.
    fn sync_calendars(
        &self,
        id: AccountId,
        account_sync: RunningSync,
        start: SyncStart,
        remote: &dyn Remote,
        calendars: Vec<CalendarId>,
    ) -> Result<Vec<(CalendarId, Option<ChangesToServer>)>> {
        let mut synced = Vec::new();
        let mut failed = None;
        let mut about_account = None;
        for calendar_id in calendars {
            let calendar_sync = self
                .sync_status()
                .start_calendar(calendar_id, start.started_by);
            // Held until the Sync Record is kept.
            let activity = self.sync_activities.begin(calendar_id);
            let synced_now = self.sync_calendar(id, remote, calendar_id, &activity, start);
            // A failure is the answer of `end`.
            let held_back = synced_now.as_ref().map_or(None, |held_back| *held_back);
            match calendar_sync.end(synced_now) {
                Ok(true) => synced.push((calendar_id, held_back)),
                Ok(false) => {}
                Err(error) if sync_status::about_account(&error) => {
                    about_account = Some(error);
                    break;
                }
                Err(error) => _ = failed.get_or_insert(error),
            }
        }
        // A "Send" refused made no request, so the Account wasn't synced either.
        if matches!(failed, Some(CoreError::CalendarNotPaused)) {
            drop(account_sync);
            return Err(CoreError::CalendarNotPaused);
        }
        let stopped = about_account.is_some();
        let ended = account_sync.end(about_account.map_or(Ok(None), Err));
        match failed {
            Some(error) if !stopped => Err(error),
            _ => ended.map(|_| synced),
        }
    }

    /// Runs the syncs the Sync Scheduler finds due now, one Account after
    /// another, and returns once they end: polls, and the syncs asked for
    /// since the last call, of whole Accounts or of some of their
    /// Calendars. The shell calls it on a thread of its own, the
    /// only one that does, every few seconds and whenever
    /// [`Core::wait_for_sync_request`] returns. A sync's failure is its
    /// Sync Status; one that isn't Offline is also logged.
    pub fn run_scheduled_syncs(&self) {
        let due = self.scheduler().take_due(self.clock.now());
        self.run_syncs(&due);
        self.scheduler().finish_batch();
        self.syncs_ran.notify_all();
    }

    /// Runs the syncs `due`, as [`Core::run_scheduled_syncs`] says.
    fn run_syncs(&self, due: &sync_scheduler::SyncRequests) {
        if due.is_empty() {
            return;
        }
        let accounts = if due.every_account() {
            server_accounts_of(&self.store())
        } else {
            Ok(due.accounts().collect())
        };
        let accounts = match accounts {
            Ok(accounts) => accounts,
            Err(error) => return log::warn!("Couldn't read the Accounts to sync: {error}"),
        };
        for id in accounts {
            // The network went away meanwhile; its return syncs them all.
            if !self.scheduler().network_available() {
                break;
            }
            let synced = self.sync_account_calendars(
                id,
                due.calendars_of(id),
                SyncStart {
                    started_by: due.started_by(id),
                    at_launch: due.at_launch(),
                    approved: None,
                },
            );
            match synced {
                Ok(_)
                | Err(CoreError::ServerUnreachable { .. } | CoreError::AccountNotFound(_)) => {}
                Err(error) => log::warn!("Syncing Account {} failed: {error}", id.0),
            }
        }
    }

    /// Waits until a sync is asked for, or at most `timeout`, for the
    /// shell's thread that runs [`Core::run_scheduled_syncs`].
    pub fn wait_for_sync_request(&self, timeout: Duration) {
        let scheduler = self.scheduler();
        // A poisoned lock panics, as everywhere `scheduler` is taken.
        let (scheduler, _timed_out) = self
            .sync_requested
            .wait_timeout_while(scheduler, timeout, |scheduler| !scheduler.has_requests())
            .unwrap();
        drop(scheduler);
    }

    /// Tries to send every Unsent Change before FreeCal quits (spec:
    /// "Quitting"): asks for a sync of each Calendar that has some, as a
    /// change does, and waits until those syncs ran or 5 seconds passed on
    /// the core's clock, whichever comes first. With no network, or no
    /// Unsent Changes, it returns at once. Returns the Sync Statuses as they are
    /// then, whose Unsent Changes are those still waiting, and whose Sync
    /// Statuses say why. A sync still running when it gives up goes on;
    /// what it doesn't send stays in the Local Store for the next launch.
    pub fn send_before_quit(&self) -> Result<SyncStatuses> {
        let deadline = self.clock.now() + SENDING_BEFORE_QUIT;
        let unsent: Vec<_> = self
            .store()
            .server_calendar_states()?
            .into_iter()
            .filter(|calendar| calendar.unsent_changes > 0)
            .collect();
        let batch = self.ask_for_sync(|scheduler| {
            if unsent.is_empty() || !scheduler.network_available() {
                return None;
            }
            for calendar in &unsent {
                scheduler.ask_calendar(
                    calendar.account_id,
                    calendar.calendar_id,
                    StartedBy::FreeCal,
                );
            }
            Some(scheduler.next_batch())
        });
        if let Some(batch) = batch {
            let mut scheduler = self.scheduler();
            while !scheduler.batch_run(batch) && self.clock.now() < deadline {
                scheduler = self
                    .syncs_ran
                    .wait_timeout(scheduler, QUIT_CLOCK_CHECK)
                    .unwrap()
                    .0;
            }
        }
        self.sync_statuses()
    }

    /// Tells the Sync Scheduler whether the window is open, which polls
    /// every 5 minutes, or FreeCal runs in the background, which polls every
    /// 15 minutes. On launch the window is open.
    pub fn set_window_open(&self, open: bool) {
        self.scheduler().set_window_open(open);
    }

    /// Asks for a sync of every server Account because of `trigger`, but
    /// not for a window focus within a minute of the last sync of every
    /// Account.
    pub fn trigger_sync(&self, trigger: SyncTrigger) {
        let now = self.clock.now();
        self.ask_for_sync(|scheduler| scheduler.trigger(trigger, now));
    }

    /// Sync now: asks for a sync of the Account `id`, or of every server
    /// Account, as started by the user. Returns at once; the Sync Status
    /// tells how it goes.
    pub fn sync_now(&self, id: Option<AccountId>) {
        self.ask_for_sync(|scheduler| match id {
            Some(id) => scheduler.ask_account(id, StartedBy::User),
            None => scheduler.ask_every_account(StartedBy::User),
        });
    }

    /// Takes in the system's network status, as the shell reads it. When
    /// the network goes away, every server Account not syncing right now is
    /// Offline without trying, and nothing syncs until it returns. Its
    /// return syncs every server Account at once, which sends what waited, but
    /// for what the Mass-Change Guard holds back.
    /// Otherwise whether an Account is Offline is decided by its requests.
    pub fn set_network_available(&self, available: bool) {
        let went_away = self.ask_for_sync(|scheduler| scheduler.set_network_available(available));
        if went_away {
            self.sync_status().mark_offline_without_trying();
        }
    }

    /// Changes the Sync Scheduler with `ask` and wakes the thread that runs
    /// the syncs when one is asked for now.
    fn ask_for_sync<T>(&self, ask: impl FnOnce(&mut SyncScheduler) -> T) -> T {
        let mut scheduler = self.scheduler();
        let asked = ask(&mut scheduler);
        if scheduler.has_requests() {
            self.sync_requested.notify_all();
        }
        asked
    }

    fn scheduler(&self) -> std::sync::MutexGuard<'_, SyncScheduler> {
        self.scheduler.lock().unwrap()
    }

    /// The Sync Status of every server Account and Calendar, with the
    /// overall status. The Local Account and its Calendars have none.
    pub fn sync_statuses(&self) -> Result<SyncStatuses> {
        self.sync_status().sync_statuses()
    }

    /// The Sync Status Keeper, the only code that touches the Running
    /// Syncs, writes a Sync Record or sends "Sync status changed".
    fn sync_status(&self) -> SyncStatusKeeper<'_> {
        SyncStatusKeeper {
            store: &self.store,
            running: &self.running_syncs,
            clock: &*self.clock,
            signals: &*self.signals,
        }
    }

    /// Syncs the Calendar `calendar_id` of `activity` both ways through the
    /// server `remote` of its Account `id`, in a sync started as `start` says,
    /// as the Sync Engine decides ([`sync::sync_calendar`]), and sends
    /// "Calendars changed" when that changed its Server read-only, even when
    /// the sync failed. Where what is unsent waits only for the next sync, as
    /// after a First Sync, it asks for that if the Calendar has something to send.
    /// One the user chose "Send" for is refused where the Calendar is no longer
    /// paused. Returns what the Mass-Change Guard held back, or how the sync
    /// failed.
    fn sync_calendar(
        &self,
        id: AccountId,
        remote: &dyn Remote,
        calendar_id: CalendarId,
        activity: &SyncActivity,
        start: SyncStart,
    ) -> Result<Option<ChangesToServer>> {
        if start.approved.is_some() {
            self.sync_status().account_of_paused(calendar_id)?;
        }
        // Sending itself makes no Snapshot, but it changes what the
        // window shows of the Events it sends: their Unsent Changes go, or
        // get a Send Failure. So does one the sync itself finds still to
        // be sent, as the server took what was sent before it.
        let may_send = history::has_something_to_send(&self.store(), calendar_id)?
            || self.store().has_unconfirmed_sent_changes(calendar_id)?;
        let record: sync::Recorder =
            &|origin, change| self.write_snapshot(origin, SnapshotRead::NothingReadBefore, change);
        let synced =
            sync::sync_calendar(remote, &self.store, activity, start, &*self.clock, record);
        if synced.server_read_only_changed {
            self.signals.send(Signal::CalendarsChanged);
        }
        if may_send {
            self.signals.send(Signal::OccurrencesChanged {
                calendar_ids: vec![calendar_id],
            });
        }
        let held_back = synced.outcome?;
        if synced.send_next && history::has_something_to_send(&self.store(), calendar_id)? {
            self.ask_for_sync(|scheduler| {
                scheduler.ask_calendar(id, calendar_id, StartedBy::FreeCal);
            });
        }
        Ok(held_back)
    }

    /// Every Calendar a server Account's server offers now, added or not;
    /// none for the Local Account.
    fn offered_calendars(&self, id: AccountId) -> Result<Vec<AvailableCalendar>> {
        self.remote(id)?
            .map_or_else(|| Ok(Vec::new()), |remote| remote.discover())
    }

    /// The Provider interface to a server Account's server, logged in with
    /// the password from the keyring; none for the Local Account.
    fn remote(&self, id: AccountId) -> Result<Option<Box<dyn Remote>>> {
        let (account, key) = {
            let store = self.store();
            (store.find_account(id)?, store.account_keyring_key(id)?)
        };
        let account = account.ok_or(CoreError::AccountNotFound(id))?;
        let (Some(server), Some(key)) = (account.server, key) else {
            return Ok(None);
        };
        let password = self
            .keyring
            .secret(&key)
            .map_err(CoreError::KeyringUnavailable)?
            .ok_or(CoreError::PasswordNotInKeyring)?;
        remote::connect(account.provider, server, password)
    }

    /// Removes a server Account with its Calendars, as
    /// [`Core::remove_calendar`] removes each, and deletes its secret from
    /// the keyring. The Local Account stays.
    pub fn remove_account(&self, id: AccountId) -> Result<()> {
        let (account, key) = {
            let store = self.store();
            (store.find_account(id)?, store.account_keyring_key(id)?)
        };
        match account.ok_or(CoreError::AccountNotFound(id))?.provider {
            Provider::Local => return Err(CoreError::LocalAccountCannotBeRemoved),
            Provider::CalDav => {}
        }
        // The keyring first: should it fail, the Account stays, and removing
        // it again can delete the secret.
        if let Some(key) = key {
            self.keyring
                .delete(&key)
                .map_err(CoreError::KeyringUnavailable)?;
        }
        history::delete_account(&self.store(), id)?;
        self.signals.send(Signal::CalendarsChanged);
        Ok(())
    }

    /// Every Calendar of every Account, in the order they were added.
    pub fn list_calendars(&self) -> Result<Vec<Calendar>> {
        self.store().list_calendars()
    }

    /// Creates a Calendar in the Local Account. Server Accounts' Calendars
    /// are added from their Available Calendars instead.
    pub fn create_calendar(
        &self,
        account_id: AccountId,
        name: &str,
        colour: Colour,
    ) -> Result<Calendar> {
        let name = calendar_name(name)?;
        let created = {
            let store = self.store();
            let account = store.find_account(account_id)?;
            match account
                .ok_or(CoreError::AccountNotFound(account_id))?
                .provider
            {
                Provider::Local => store.write(|database_transaction| {
                    database_transaction.insert_calendar(account_id, name, &colour)
                })?,
                Provider::CalDav => return Err(CoreError::NotLocalAccount(account_id)),
            }
        };
        self.signals.send(Signal::CalendarsChanged);
        Ok(created)
    }

    pub fn rename_calendar(&self, id: CalendarId, name: &str) -> Result<()> {
        let name = calendar_name(name)?;
        self.store()
            .write(|database_transaction| database_transaction.set_calendar_name(id, name))?;
        self.signals.send(Signal::CalendarsChanged);
        Ok(())
    }

    pub fn recolour_calendar(&self, id: CalendarId, colour: Colour) -> Result<()> {
        self.store()
            .write(|database_transaction| database_transaction.set_calendar_colour(id, &colour))?;
        self.signals.send(Signal::CalendarsChanged);
        Ok(())
    }

    /// Deletes a Local Calendar with all its Events and its part of the
    /// Calendar History.
    pub fn delete_calendar(&self, id: CalendarId) -> Result<()> {
        self.delete_local_copy(id, false)
    }

    /// Removes a server Account's Calendar from FreeCal: deletes its local
    /// copy with all its Events, as [`Core::delete_calendar`] does, and
    /// leaves it on the server, where it is an Available Calendar again.
    pub fn remove_calendar(&self, id: CalendarId) -> Result<()> {
        self.delete_local_copy(id, true)
    }

    /// Deletes a Calendar's local copy if it is a server Account's Calendar,
    /// as `from_server` asks, or a Local Calendar if not.
    fn delete_local_copy(&self, id: CalendarId, from_server: bool) -> Result<()> {
        {
            let store = self.store();
            let account_id = store.find_calendar(id)?.account_id;
            let account = store.find_account(account_id)?;
            match (
                account
                    .ok_or(CoreError::AccountNotFound(account_id))?
                    .provider,
                from_server,
            ) {
                (Provider::Local, false) | (Provider::CalDav, true) => {}
                (Provider::Local, true) => return Err(CoreError::NotServerCalendar(id)),
                (Provider::CalDav, false) => return Err(CoreError::NotLocalCalendar(id)),
            }
            history::delete_calendar(&store, id)?;
        }
        self.signals.send(Signal::CalendarsChanged);
        Ok(())
    }

    /// Shows or hides a Calendar's Events.
    pub fn set_calendar_shown(&self, id: CalendarId, shown: bool) -> Result<()> {
        self.store()
            .write(|database_transaction| database_transaction.set_calendar_shown(id, shown))?;
        self.signals.send(Signal::CalendarsChanged);
        Ok(())
    }

    /// Marks a Calendar read-only in FreeCal, or unmarks it (US-17, US-19).
    /// A Calendar whose server doesn't let the user change it stays
    /// read-only whatever the mark.
    pub fn set_calendar_read_only(&self, id: CalendarId, read_only: bool) -> Result<()> {
        self.store().write(|database_transaction| {
            database_transaction.set_calendar_read_only(id, read_only)
        })?;
        self.signals.send(Signal::CalendarsChanged);
        Ok(())
    }

    /// Shows one Calendar and hides every other Calendar in all Accounts.
    pub fn show_only_calendar(&self, id: CalendarId) -> Result<()> {
        self.store()
            .write(|database_transaction| database_transaction.show_only_calendar(id))?;
        self.signals.send(Signal::CalendarsChanged);
        Ok(())
    }

    /// The Occurrences of shown Calendars on the dates `from` up to `to`
    /// (exclusive), in the Display Time Zone and ordered by start. Recurring
    /// Events are expanded here, in wall time in their Event Time Zone, and
    /// their Exceptions stand in for the Occurrences they changed. One
    /// read, in one Database Transaction, so every Occurrence Reference
    /// names the same Snapshot.
    pub fn occurrences(&self, from: NaiveDate, to: NaiveDate) -> Result<Vec<Occurrence>> {
        self.in_one_read(|read| event::occurrences(read, from, to, self.clock.time_zone()))
    }

    /// The details of the Occurrence `identity`, everything its details and
    /// editor show, in one read: an Occurrence of the rule's own times and
    /// Occurrence Kind with its Recurring Event's other values, or, for an
    /// identity without a recurrence ID, a single Event's or an Exception's
    /// own ([`OccurrenceDetails`]). [`CoreError::EventNotFound`] where its
    /// Event is gone, [`CoreError::OccurrenceNotFound`] where the Event is
    /// current but the identity names none of its Occurrences, a Recurring
    /// Event's ID alone too ([`Opened::load_details`]). One read, in one
    /// Database Transaction, whose Snapshot its Occurrence Reference names.
    pub fn occurrence_details(&self, identity: &OccurrenceIdentity) -> Result<OccurrenceDetails> {
        self.in_one_read(|read| Opened::load_details(read, self.clock.time_zone(), identity))
    }

    /// An Event's History (ADR 0023, "An Event's History"): one line per
    /// Version Span, newest first, each with when and how its Snapshot was
    /// made and what differs from the line before, the times in the Display
    /// Time Zone. For an Exception, its Recurring Event's from before it
    /// follow. A deleted Event's ID reads its History too.
    /// [`CoreError::EventNotFound`] for an ID with no Version Spans.
    pub fn event_history(&self, id: EventEntryId) -> Result<Vec<EventHistoryLine>> {
        history::event_history(&self.store(), id, self.clock.time_zone())
    }

    /// Creates an Event in a writable Calendar, a Recurring Event when the
    /// draft has a repeat rule, and answers the new Event Entry's ID, as
    /// [`Core::edit_event`] answers the one it wrote. The Snapshot is one
    /// Database Transaction (`history::write_snapshot`) and nothing is read
    /// after it, so a failure means nothing was created.
    pub fn create_event(&self, draft: EventDraft) -> Result<EventEntryId> {
        let zone = self.clock.time_zone();
        let action = user_action(UserAction::Created);
        self.write_snapshot(action, SnapshotRead::NothingReadBefore, |snapshot_writer| {
            event::create_event(snapshot_writer, zone, draft)
        })
    }

    /// Changes an Event, possibly moving it to another writable Calendar.
    /// A timed Event keeps its Event Time Zones, and what the user left as
    /// it was stays exactly as stored: an unchanged time its wall time, an
    /// unchanged description its original bytes, even if it was HTML, and an
    /// unchanged repeat rule its stored rule. It changes a single Event or
    /// an Exception alone, given by the [`OccurrenceReference`] of the kind
    /// single its details were read with; an Occurrence of a Recurring Event
    /// is changed in a scope ([`Core::edit_occurrence`]), and one handed
    /// here, as any reference no read gave, is a bug that stops FreeCal
    /// ([`Opened::find_as_read`]; ADR 0020, "No Recurring Event is opened
    /// whole"; ADR 0021, "A call the window never makes"). The
    /// Event is a Stale Edit where it changed or was deleted since, always
    /// refused with [`CoreError::ChangedSinceRead`], writing nothing (ADR
    /// 0027). Gives back the ID of the Event afterwards, a new one after a
    /// move to another Calendar, which an Undo of the move takes back to the
    /// old one.
    pub fn edit_event(
        &self,
        reference: &OccurrenceReference,
        draft: EventDraft,
    ) -> Result<EventEntryId> {
        self.edit_whole(
            Handed::of(reference, "edit_event"),
            reference.snapshot,
            Edit::Draft(draft),
        )
    }

    /// Moves an Event to another time, as a drag or a resize in the grid
    /// does, and leaves everything else as stored. `shown_times` is in the
    /// Display Time Zone; a timed Event keeps its Event Time Zones. A single
    /// Event or an Exception moves alone, refused as [`Core::edit_event`]
    /// refuses a change, an Occurrence of a Recurring Event a bug as there.
    /// Gives back the ID of the Event afterwards, which a move in time keeps,
    /// as [`Core::edit_event`] does.
    pub fn reschedule_event(
        &self,
        reference: &OccurrenceReference,
        shown_times: ShownTimes,
    ) -> Result<EventEntryId> {
        self.edit_whole(
            Handed::of(reference, "reschedule_event"),
            reference.snapshot,
            Edit::Reschedule(shown_times),
        )
    }

    /// Changes an Event of the kind single alone, handed it as read at
    /// the Snapshot `read`, and gives back its ID afterwards
    /// ([`event::edit_event`]).
    fn edit_whole(&self, handed: Handed, read: SnapshotId, edit: Edit) -> Result<EventEntryId> {
        let zone = self.clock.time_zone();
        let origin = edit.user_action(self.calendar_of(handed.identity.event)?);
        self.write_snapshot(origin, SnapshotRead::Handed(read), |snapshot_writer| {
            event::edit_event(snapshot_writer, zone, handed, edit)
        })
    }

    /// Whether the Occurrence `reference` names is still as it was read, so
    /// that a change to it alone isn't refused as a Stale Edit
    /// ([`Opened::is_read_current`]): no where it changed or was deleted
    /// since. The window asks it for the open editor. A change in a wider
    /// scope can be refused all the same, for an Exception changed since. A
    /// reference no read gave is a bug that stops FreeCal, as in a change.
    pub fn is_read_current(&self, reference: &OccurrenceReference) -> Result<bool> {
        let handed = Handed::of(reference, "is_read_current");
        self.in_one_read(|transaction| {
            Opened::is_read_current(&**transaction, handed, reference.snapshot)
        })
    }

    /// The Calendar of the Event Entry `id`, for the origin of a change to
    /// it; [`CoreError::EventNotFound`] for an ID that names none. Read
    /// outside the change's Database Transaction, which is safe as an Event
    /// Entry never changes its Calendar (ADR 0023), which the trigger
    /// `event_entry_never_changes` holds.
    fn calendar_of(&self, id: EventEntryId) -> Result<CalendarId> {
        let found = self.store().calendar_and_uid_of(id)?;
        Ok(found.ok_or(CoreError::EventNotFound)?.0)
    }

    /// Changes one Occurrence of a Recurring Event, given by the
    /// [`OccurrenceReference`] its [`Occurrence`] or its details were read
    /// with, in the scope `choice` names, refused with
    /// [`CoreError::ChangedSinceRead`], writing nothing, where the
    /// Occurrence changed since: its Recurring Event, or an Exception made
    /// or changed at it; in "this and following events" and "all events",
    /// which write Exceptions the window never read, also where any of the
    /// Event's Event Entries changed since the Snapshot of the counts
    /// `choice` carries, the Scope Prompt's. The scope is
    /// alone, as an Exception; with every later one, as a Recurring Event of
    /// their own; or with all of them. What the user changed is what differs
    /// from the Occurrence as it was. Exceptions in the scope keep what they
    /// changed on their own, unless `choice` asks for them to take the
    /// change as well, and those whose Occurrence the change drops are
    /// removed or kept as single Events as it says (see
    /// [`Core::exception_counts`]). It takes an Occurrence of the rule or an
    /// Exception of the kind Exception; an Exception that names no
    /// Occurrence of its rule is of the kind single (ADR 0022), changed by
    /// [`Core::edit_event`], and handed here, as any reference no read gave,
    /// is a bug that stops FreeCal ([`Opened::find_as_read`]). Gives back
    /// the ID of the Event the Occurrence belongs to afterwards: the
    /// Exception it became or that changed it, else its Recurring Event, or
    /// the Event it became in another Calendar.
    pub fn edit_occurrence(
        &self,
        reference: &OccurrenceReference,
        choice: ScopeChoice,
        draft: EventDraft,
    ) -> Result<EventEntryId> {
        self.edit_in_scope(
            Handed::of(reference, "edit_occurrence"),
            reference.snapshot,
            choice,
            Edit::Draft(draft),
        )
    }

    /// Moves one Occurrence of a Recurring Event to another time in a scope,
    /// as a drag or a resize in the grid does (see [`Core::edit_occurrence`]).
    pub fn reschedule_occurrence(
        &self,
        reference: &OccurrenceReference,
        choice: ScopeChoice,
        shown_times: ShownTimes,
    ) -> Result<EventEntryId> {
        self.edit_in_scope(
            Handed::of(reference, "reschedule_occurrence"),
            reference.snapshot,
            choice,
            Edit::Reschedule(shown_times),
        )
    }

    /// The Exceptions with values of their own that the edit `draft` of one
    /// Occurrence of a Recurring Event, given as for
    /// [`Core::edit_occurrence`], reaches in "this and following events" and
    /// in "all events", besides the Occurrence itself: those that stay and
    /// those whose Occurrence it drops, counted by the step that then
    /// carries them over. None only for an Exception that names no
    /// Occurrence of its rule, which is of the kind single, so that the
    /// check of the read stops FreeCal first as for any reference no read
    /// gave ([`Opened::find_as_read`]). Refused where the Occurrence changed
    /// since it was read, as [`Core::edit_occurrence`] refuses the edit, so
    /// that the Scope Prompt never counts for a stale read. One read, in one
    /// Database Transaction, whose Snapshot the counts carry, which the
    /// choice of a wider scope hands back.
    pub fn exception_counts(
        &self,
        reference: &OccurrenceReference,
        draft: EventDraft,
    ) -> Result<Option<ExceptionCounts>> {
        self.counts_in_scope(
            Handed::of(reference, "exception_counts"),
            reference.snapshot,
            &Edit::Draft(draft),
        )
    }

    /// The [`Core::exception_counts`] of a move of one Occurrence, as
    /// [`Core::reschedule_occurrence`] would make it.
    pub fn reschedule_exception_counts(
        &self,
        reference: &OccurrenceReference,
        shown_times: ShownTimes,
    ) -> Result<Option<ExceptionCounts>> {
        self.counts_in_scope(
            Handed::of(reference, "reschedule_exception_counts"),
            reference.snapshot,
            &Edit::Reschedule(shown_times),
        )
    }

    /// The counts [`Core::exception_counts`] gives for `edit`, of
    /// the Occurrence `handed` as read at the Snapshot `read`.
    fn counts_in_scope(
        &self,
        handed: Handed,
        read: SnapshotId,
        edit: &Edit,
    ) -> Result<Option<ExceptionCounts>> {
        let zone = self.clock.time_zone();
        self.in_one_read(|counted| event::exception_counts(counted, zone, handed, read, edit))
    }

    /// Changes one Occurrence in a scope, handed it as read at the
    /// Snapshot `read`, and gives back the ID of the Event it belongs to
    /// afterwards ([`event::edit_occurrence`]).
    fn edit_in_scope(
        &self,
        handed: Handed,
        read: SnapshotId,
        choice: ScopeChoice,
        edit: Edit,
    ) -> Result<EventEntryId> {
        let zone = self.clock.time_zone();
        let origin = edit.user_action(self.calendar_of(handed.identity.event)?);
        self.write_snapshot(origin, SnapshotRead::Handed(read), |snapshot_writer| {
            event::edit_occurrence(snapshot_writer, zone, handed, choice, edit)
        })
    }

    /// Deletes an Event from a writable Calendar, given by the
    /// [`OccurrenceReference`] its details or one of its Occurrences were
    /// read with, refused as [`Core::edit_occurrence`] refuses a change
    /// ([`event::delete_event`]), of any kind: changed since the read; a
    /// reference no read gave is a bug. For an Occurrence of the rule or an
    /// Exception of the [`OccurrenceKind`] Exception, that is the whole
    /// Recurring Event with all its Exceptions, also those made since the read, which the
    /// reference doesn't cover (decided in ticket 295: the user asked for
    /// the whole series, and one Undo takes it back); an Event of the kind
    /// single, a single-kind Exception too, goes alone.
    pub fn delete_event(&self, reference: &OccurrenceReference) -> Result<()> {
        let read = SnapshotRead::Handed(reference.snapshot);
        self.write_snapshot(user_action(UserAction::Deleted), read, |snapshot_writer| {
            event::delete_event(snapshot_writer, Handed::of(reference, "delete_event"))
        })
    }

    /// Deletes one Occurrence of a Recurring Event, given by the
    /// [`OccurrenceReference`] its [`Occurrence`] or its details were read
    /// with, refused as [`Core::edit_occurrence`] refuses a change, and
    /// leaves the rest of the Recurring Event in place: the Occurrence
    /// becomes a cancelled Exception, and an Exception that changed it is
    /// deleted. It takes an Occurrence of the rule or an Exception of the kind
    /// Exception; an Event of the kind single, handed here, as any reference
    /// no read gave, is a bug that stops FreeCal ([`Opened::find_as_read`]).
    /// One read before the rule changed is refused as changed since the
    /// read.
    pub fn delete_occurrence(&self, reference: &OccurrenceReference) -> Result<()> {
        let read = SnapshotRead::Handed(reference.snapshot);
        self.write_snapshot(user_action(UserAction::Deleted), read, |snapshot_writer| {
            event::cancel_occurrence(snapshot_writer, Handed::of(reference, "delete_occurrence"))
        })
    }

    /// Previews importing `file`, an `.ics` file or a `.zip` of them, into a
    /// Calendar: how many Events are new, how many it already has (same
    /// UID), and which zones floating times were pinned to. Stores nothing.
    pub fn preview_import(
        &self,
        file: &ImportFile,
        calendar_id: CalendarId,
    ) -> Result<ImportPreview> {
        let (existing, pinned) = {
            let store = self.store();
            store.find_calendar(calendar_id)?;
            (
                store.event_uids(calendar_id)?,
                store.pinned_zones(calendar_id)?,
            )
        };
        let pinning = PinningZones::new(pinned, self.clock.time_zone());
        import::preview(file, calendar_id, &existing, &pinning)
    }

    /// Runs a previewed import into a writable Calendar, doing with the
    /// Events it already has what `existing` says, as one Snapshot.
    pub fn run_import(
        &self,
        preview: &ImportPreview,
        existing: ExistingEvents,
    ) -> Result<ImportOutcome> {
        // Until ticket 318 hands it the Snapshot the preview read.
        let read = SnapshotRead::NothingReadBefore;
        self.write_snapshot(SnapshotOrigin::Import, read, |snapshot_writer| {
            import::run(snapshot_writer, preview, existing)
        })
    }

    /// Ctrl+Z (ADR 0020, "Ctrl+Z and redo scan the line"): takes back the
    /// newest change of the user's own or redo not taken back yet, across
    /// all Calendars, whole, with an Undo, a Snapshot of its own; or says
    /// why it is blocked, writing nothing (ADR 0027). One whose every Event
    /// is in a Read-only Calendar is passed over.
    pub fn ctrl_z(&self) -> Result<UndoReply> {
        // Until ticket 313 hands it the Snapshot the window read.
        self.write_snapshot(
            SnapshotOrigin::Undo,
            SnapshotRead::NothingReadBefore,
            history::ctrl_z,
        )
    }

    /// Redo (ADR 0020, "A redo"): takes back the newest Undo not taken back
    /// yet, as [`Core::ctrl_z`] does a change, with a redo, a Snapshot of its
    /// own; after a change of the user's own since, there is nothing to take
    /// back.
    pub fn redo(&self) -> Result<UndoReply> {
        // Until ticket 313 hands it the Snapshot the window read.
        self.write_snapshot(
            SnapshotOrigin::Redo,
            SnapshotRead::NothingReadBefore,
            history::redo,
        )
    }

    /// Runs `change` as one Snapshot of `origin`, handed the Snapshot `read`
    /// its caller read at, and sends "Occurrences changed" for the Calendars of
    /// which it changed what the window shows.
    fn write_snapshot<T>(
        &self,
        origin: SnapshotOrigin,
        read: SnapshotRead,
        change: impl FnOnce(&mut SnapshotWriter) -> Result<T>,
    ) -> Result<T> {
        let made_at = self.clock.now().timestamp();
        let written = history::write_snapshot(&self.store(), origin, made_at, read, change)?;
        Ok(self.signal(written, origin))
    }

    /// Sends "Occurrences changed" for the Calendars of which a Snapshot just
    /// made, or a change without one, changed what the window shows, once the
    /// Store lock is released. A change of `origin` other than a sync can add
    /// or end Unsent Changes, so it also sends "Sync status changed" for those
    /// of its Calendars that are a server Account's, and their Accounts; a sync
    /// sends its own as it ends.
    fn signal<T>(&self, written: history::Written<T>, origin: SnapshotOrigin) -> T {
        if !written.calendars.is_empty() {
            if !origin.is_incoming_sync() {
                self.after_local_change(&written.calendars);
            }
            self.signals.send(Signal::OccurrencesChanged {
                calendar_ids: written.calendars,
            });
        }
        written.value
    }

    /// Sends "Sync status changed" for those of `calendars` that are a
    /// server Account's, and for their Accounts, as their Unsent Changes may
    /// have changed, and asks for a sync of those Calendars alone, which
    /// sends the change right after it, unless the Mass-Change Guard holds it
    /// back. A sync of a Calendar runs both
    /// ways, so its Incoming Sync also brings in at once what the change's
    /// send leaves to it, such as a UID handed on after a delete. Nothing
    /// is asked for a Calendar whose Account is Offline: a Poll, or the
    /// network's return, sends its changes (ticket 18).
    fn after_local_change(&self, calendars: &[CalendarId]) {
        let to_send = self.sync_status().after_local_change(calendars);
        if !to_send.is_empty() {
            self.ask_for_sync(|scheduler| {
                for (account, calendar) in &to_send {
                    scheduler.ask_calendar(*account, *calendar, StartedBy::FreeCal);
                }
            });
        }
    }

    /// The Local Store, locked. Signals are sent only after the lock is
    /// released, so a subscriber can read straight away.
    fn store(&self) -> std::sync::MutexGuard<'_, Store> {
        self.store.lock().unwrap()
    }

    /// What `read` reads in one Database Transaction, which it only reads
    /// in: dropped, it keeps nothing.
    fn in_one_read<T>(&self, read: impl FnOnce(&DatabaseTransaction) -> Result<T>) -> Result<T> {
        let store = self.store();
        let transaction = store.begin()?;
        read(&transaction)
    }
}

/// Takes the exclusive lock on the Local Store in `data_dir`, which
/// `freecal.lock` next to it stands for.
fn lock_local_store(data_dir: &Path) -> Result<File> {
    let lock = File::options()
        .write(true)
        .create(true)
        .truncate(false)
        .open(data_dir.join("freecal.lock"))?;
    match lock.try_lock() {
        Ok(()) => Ok(lock),
        Err(TryLockError::WouldBlock) => Err(CoreError::LocalStoreInUse),
        Err(TryLockError::Error(error)) => Err(error.into()),
    }
}

/// Every server Account in the Local Store, in the order they were added.
fn server_accounts_of(store: &Store) -> Result<Vec<AccountId>> {
    Ok(store
        .list_accounts()?
        .into_iter()
        .filter(|account| account.provider != Provider::Local)
        .map(|account| account.id)
        .collect())
}

/// The Snapshot's origin of a user action of the kind `action`.
fn user_action(action: UserAction) -> SnapshotOrigin {
    SnapshotOrigin::UserAction { action }
}
