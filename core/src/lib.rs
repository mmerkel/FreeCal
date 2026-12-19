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
#[allow(dead_code, reason = "until tickets 180 and 189 compare by it")]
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
#[cfg_attr(not(test), expect(dead_code, reason = "unused until ticket 201"))]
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
pub use calendar::{AvailableCalendar, Calendar, CalendarId, Colour};
pub use clock::{Clock, SystemClock};
pub use error::{CoreError, ErrorCode};
pub use event::{
    Apart, Event, EventDraft, EventKind, EventTimes, ExceptionCounts, Frequency, Occurrence,
    OccurrenceName, RecurrenceId, Repeat, RepeatEnd, Scope, ScopeChoice, ScopeExceptions,
    ServerObject, ShownTimes, TakenFields, UnsentChange,
};
pub use history::{
    AsksFirst, ChangedIn, EventHistoryChange, EventHistoryLine, FieldGroupChange, LaterChange,
    LeftOut, LeftOutReason, MoveSideTakenBack, NamedChange, ScheduleShown, ShownGroup, SnapshotId,
    SnapshotOrigin, UndoAnswer, UndoReply, Undone, Unwritable, UserAction,
};
pub use import::{
    ExistingEvents, ImportFile, ImportOutcome, ImportPreview, ImportSummary, ImportedEvent,
    MAX_IMPORT_ENTRIES, MAX_IMPORT_SIZE, PinnedZone,
};
pub use keyring::{Keyring, KeyringError};
use logged::WindowLogLines;
pub use logged::{panic_line, panic_text};
pub use remote::FIRST_SYNC_PAGE;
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
use event::{Edit, Opened};
use history::SnapshotWriter;
use ical::read::PinningZones;
use remote::Remote;
use store::{CalendarToSync, Store};
pub use store::{EventEntryId, StoreCheckViolation, check_local_store};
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
            "FreeCal: {} on {}",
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
    /// Then their First Syncs pull their Events, as a sync of the Account
    /// that the user started and that syncs only them (see
    /// [`Core::sync_account`]): their Sync Status and the Account's say
    /// Syncing from when they are added, and each First Sync commits page
    /// by page. A failure ends their syncs and the Account's as in any sync
    /// of the Account, and is returned; the Calendars stay added, with the
    /// Events pulled so far, and the next sync runs the rest of their First
    /// Syncs.
    pub fn add_calendars(&self, account_id: AccountId, urls: &[String]) -> Result<Vec<Calendar>> {
        let remote = self.remote(account_id)?;
        let offered = offered_by(remote.as_deref())?;
        let add = |store: &Store| {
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
            })
        };
        let Some(remote) = remote else {
            let added = add(&self.store())?;
            self.signals.send(Signal::CalendarsChanged);
            return Ok(added);
        };
        let added = self.sync_status().add_calendars(account_id, add)?;
        let calendars = added
            .calendars
            .iter()
            .zip(urls)
            .zip(added.calendar_syncs)
            .map(|((calendar, url), sync)| ((calendar.id, url.clone(), None), Some(sync)))
            .collect();
        // Adding them read their privileges already.
        self.sync_calendars(
            added.account_sync,
            StartedBy::User,
            false,
            remote.as_ref(),
            calendars,
        )?;
        Ok(added.calendars)
    }

    /// Syncs a server Account on demand: each Calendar's Unsent Changes are
    /// sent first (see [`Core::sync_calendar`]), then each
    /// Calendar gets what changed on its server since its last sync,
    /// fetching only that where the server can tell (see
    /// [`Remote::changes`]). Each Calendar's
    /// Incoming Sync is one Snapshot of the origin Incoming Sync, in
    /// Read-only Calendars too, and sends one "Occurrences changed" once
    /// committed; an Incoming Sync that changes nothing makes no Snapshot.
    /// A Calendar whose First Sync is unfinished gets the rest of it: page
    /// by page while it holds
    /// nothing from its server yet, otherwise as one Incoming Sync. A
    /// Calendar syncing now, or removed meanwhile, is left out.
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
    /// A sync the user starts looks for permissions the server granted
    /// again, as [`sync::sync_calendar`] says.
    pub fn sync_account(&self, id: AccountId, started_by: StartedBy) -> Result<Vec<CalendarId>> {
        self.sync_account_calendars(id, None, started_by, false)
    }

    /// [`Core::sync_account`] for only the Calendars `only` of the Account,
    /// or all of them when none is given, within the launch sync when
    /// `at_launch`. A sync the user starts and the launch sync look for
    /// permissions granted again (ticket 130). The Account's Sync Status
    /// says Syncing while they sync, and ends as for a sync of all of them.
    fn sync_account_calendars(
        &self,
        id: AccountId,
        only: Option<&BTreeSet<CalendarId>>,
        started_by: StartedBy,
        at_launch: bool,
    ) -> Result<Vec<CalendarId>> {
        let account = self.store().find_account(id)?;
        if account.ok_or(CoreError::AccountNotFound(id))?.provider == Provider::Local {
            return Ok(Vec::new());
        }
        let account_sync = self.sync_status().start_account(id, started_by);
        let to_sync = self.remote(id).and_then(|remote| {
            let calendars = self.store().server_calendars(id)?;
            Ok(remote.map(|remote| (remote, calendars)))
        });
        match to_sync {
            Ok(Some((remote, calendars))) => self.sync_calendars(
                account_sync,
                started_by,
                at_launch,
                remote.as_ref(),
                calendars
                    .into_iter()
                    .filter(|(calendar_id, ..)| only.is_none_or(|only| only.contains(calendar_id)))
                    .map(|calendar| (calendar, None))
                    .collect(),
            ),
            // No server to sync with, or a failure about the Account before
            // any Calendar.
            other => account_sync.end(other.map(drop)).map(|_| Vec::new()),
        }
    }

    /// Syncs the Calendars `calendars` of a server Account, in order,
    /// through its server `remote`, in the Account's Running Sync
    /// `account_sync`, started by `started_by`, within the launch sync when
    /// `at_launch`, and ends that. The Calendars
    /// paired with a Running Sync are syncing already, as
    /// [`Core::add_calendars`] starts them; any other syncing now is left
    /// out. A failure about the whole Account stops it: the Calendars it
    /// didn't reach keep their Sync Status as it was before, and the next
    /// sync reaches them. Each Calendar's sync and the Account's end as
    /// [`Core::sync_account`] says; the first error is returned.
    fn sync_calendars(
        &self,
        account_sync: RunningSync,
        started_by: StartedBy,
        at_launch: bool,
        remote: &dyn Remote,
        calendars: Vec<(CalendarToSync, Option<RunningSync>)>,
    ) -> Result<Vec<CalendarId>> {
        let mut synced = Vec::new();
        let mut failed = None;
        let mut about_account = None;
        // The Calendars it doesn't reach end as before the sync, as the
        // loop drops their Running Syncs.
        for (calendar @ (calendar_id, ..), started) in calendars {
            let calendar_sync = match started {
                Some(calendar_sync) => calendar_sync,
                None => match self.sync_status().start_calendar(calendar_id, started_by) {
                    Some(calendar_sync) => calendar_sync,
                    None => continue,
                },
            };
            match calendar_sync.end(self.sync_calendar(remote, &calendar, started_by, at_launch)) {
                Ok(changed) => synced.extend(changed),
                Err(error) if sync_status::about_account(&error) => {
                    about_account = Some(error);
                    break;
                }
                Err(error) => _ = failed.get_or_insert(error),
            }
        }
        let stopped = about_account.is_some();
        let ended = account_sync.end(about_account.map_or(Ok(()), Err));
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
                due.started_by(id),
                due.at_launch(),
            );
            match synced {
                Ok(_) | Err(CoreError::ServerUnreachable(_) | CoreError::AccountNotFound(_)) => {}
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
    /// the core's clock, whichever comes first. With no network, or nothing
    /// to send, it returns at once. Returns the Sync Statuses as they are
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
                scheduler.ask_calendar(calendar.account_id, calendar.calendar_id);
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
    /// return syncs every server Account at once, which sends what waited.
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

    /// Syncs `calendar` both ways through its Account's server `remote`, in
    /// a sync started by `started_by`, the launch sync when `at_launch`, as
    /// the Sync Engine decides ([`sync::sync_calendar`]), and sends
    /// "Calendars changed" when that changed its Server read-only, even when
    /// the sync failed. Returns the Calendar, or how the sync failed.
    fn sync_calendar(
        &self,
        remote: &dyn Remote,
        calendar: &CalendarToSync,
        started_by: StartedBy,
        at_launch: bool,
    ) -> Result<CalendarId> {
        // Sending makes no Snapshot, but it changes what the
        // window shows of the Events it sends: their Unsent Changes go, or
        // get a Send Failure.
        let had_unsent = !self.store().unsent_uids(calendar.0)?.is_empty();
        let record: sync::Recorder = &|origin, change| self.write_snapshot(origin, change);
        let synced = sync::sync_calendar(
            remote,
            &self.store,
            calendar,
            started_by,
            at_launch,
            &*self.clock,
            record,
        );
        if synced.server_read_only_changed {
            self.signals.send(Signal::CalendarsChanged);
        }
        if had_unsent {
            self.signals.send(Signal::OccurrencesChanged {
                calendar_ids: vec![calendar.0],
            });
        }
        synced.outcome.map(|()| calendar.0)
    }

    /// Every Calendar a server Account's server offers now, added or not;
    /// none for the Local Account.
    fn offered_calendars(&self, id: AccountId) -> Result<Vec<AvailableCalendar>> {
        offered_by(self.remote(id)?.as_deref())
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
    /// their Exceptions stand in for the Occurrences they changed.
    pub fn occurrences(&self, from: NaiveDate, to: NaiveDate) -> Result<Vec<Occurrence>> {
        event::occurrences(&self.store(), from, to, self.clock.time_zone())
    }

    /// An Event with everything its details and editor show.
    pub fn event(&self, id: EventEntryId) -> Result<Event> {
        let store = self.store();
        Opened::load(&*store, id)?.to_event(&store, self.clock.time_zone())
    }

    /// The Server Object an Event belongs to (ADR 0015), as the server last
    /// gave it: the object holding its UID in its Calendar, for an
    /// Exception too. None for an Event no object holds, such as one not on
    /// a server yet.
    pub fn original_server_data(&self, id: EventEntryId) -> Result<Option<ServerObject>> {
        let store = self.store();
        let event_entry = Opened::load(&*store, id)?.event_entry();
        store.server_object_of_event(event_entry)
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
    /// draft has a repeat rule.
    pub fn create_event(&self, draft: EventDraft) -> Result<Event> {
        let zone = self.clock.time_zone();
        let created = self.write_snapshot(user_action(UserAction::Created), |snapshot_writer| {
            event::create_event(snapshot_writer, zone, draft)
        })?;
        self.event(created)
    }

    /// Changes an Event, possibly moving it to another writable Calendar.
    /// A timed Event keeps its Event Time Zones, and what the user left as
    /// it was stays exactly as stored: an unchanged time its wall time, an
    /// unchanged description its original bytes, even if it was HTML, and an
    /// unchanged repeat rule its stored rule. A Recurring Event changes with
    /// all its Occurrences, from its first date, and an Exception alone (see
    /// [`Core::edit_occurrence`]). Gives back the ID of the Event
    /// afterwards: a new one after a move to another Calendar, which an
    /// Undo of the move takes back to the old one.
    pub fn edit_event(&self, id: EventEntryId, draft: EventDraft) -> Result<EventEntryId> {
        self.edit_whole(id, Edit::Draft(draft))
    }

    /// Moves an Event to another time, as a drag or a resize in the grid
    /// does, and leaves everything else as stored. `shown_times` is in the Display
    /// Time Zone; a timed Event keeps its Event Time Zones. A Recurring Event
    /// moves with all its Occurrences, and an Exception alone. Gives back
    /// the ID of the Event afterwards, which a move in time keeps.
    pub fn reschedule_event(
        &self,
        id: EventEntryId,
        shown_times: ShownTimes,
    ) -> Result<EventEntryId> {
        self.edit_whole(id, Edit::Reschedule(shown_times))
    }

    /// Changes an Event as a whole, and gives back the ID of the Event
    /// afterwards ([`event::edit_event`]).
    fn edit_whole(&self, id: EventEntryId, edit: Edit) -> Result<EventEntryId> {
        let zone = self.clock.time_zone();
        let origin = edit.user_action(self.calendar_of(id)?);
        self.write_snapshot(origin, |snapshot_writer| {
            event::edit_event(snapshot_writer, zone, id, edit)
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
    /// [`OccurrenceName`] its [`Occurrence`] has, in the scope `choice` names:
    /// alone, as an Exception; with every later one, as a Recurring Event of
    /// their own; or with all of them. What the user changed is what differs
    /// from the Occurrence as it was. Exceptions in the scope keep what they
    /// changed on their own, unless `choice` asks for them to take the
    /// change as well, and those whose Occurrence the change drops are
    /// removed or kept as single Events as it says (see
    /// [`Core::exception_counts`]). An Exception that names no Occurrence of
    /// its rule is changed alone, whatever the scope (ADR 0022). Gives back
    /// the ID of the Event the Occurrence belongs to afterwards: the
    /// Exception it became or that changed it, else its Recurring Event, or
    /// the Event it became in another Calendar.
    pub fn edit_occurrence(
        &self,
        name: &OccurrenceName,
        choice: ScopeChoice,
        draft: EventDraft,
    ) -> Result<EventEntryId> {
        self.edit_in_scope(name, choice, Edit::Draft(draft))
    }

    /// Moves one Occurrence of a Recurring Event to another time in a scope,
    /// as a drag or a resize in the grid does (see [`Core::edit_occurrence`]).
    pub fn reschedule_occurrence(
        &self,
        name: &OccurrenceName,
        choice: ScopeChoice,
        shown_times: ShownTimes,
    ) -> Result<EventEntryId> {
        self.edit_in_scope(name, choice, Edit::Reschedule(shown_times))
    }

    /// The Exceptions with values of their own that the edit `draft` of one
    /// Occurrence of a Recurring Event, given as for
    /// [`Core::edit_occurrence`], reaches in "this and following events" and
    /// in "all events", besides the Occurrence itself: those that stay and
    /// those whose Occurrence it drops, counted by the step that then
    /// carries them over. None when the edit can only be to the Occurrence
    /// alone, with no Scope Prompt: an Exception that names no Occurrence
    /// of its rule (ADR 0022).
    pub fn exception_counts(
        &self,
        name: &OccurrenceName,
        draft: EventDraft,
    ) -> Result<Option<ExceptionCounts>> {
        let zone = self.clock.time_zone();
        event::exception_counts(&*self.store(), zone, name, &Edit::Draft(draft))
    }

    /// The [`Core::exception_counts`] of a move of one Occurrence, as
    /// [`Core::reschedule_occurrence`] would make it.
    pub fn reschedule_exception_counts(
        &self,
        name: &OccurrenceName,
        shown_times: ShownTimes,
    ) -> Result<Option<ExceptionCounts>> {
        let zone = self.clock.time_zone();
        let edit = Edit::Reschedule(shown_times);
        event::exception_counts(&*self.store(), zone, name, &edit)
    }

    /// Changes one Occurrence in a scope, and gives back the ID of the
    /// Event it belongs to afterwards ([`event::edit_occurrence`]).
    fn edit_in_scope(
        &self,
        name: &OccurrenceName,
        choice: ScopeChoice,
        edit: Edit,
    ) -> Result<EventEntryId> {
        let zone = self.clock.time_zone();
        let origin = edit.user_action(self.calendar_of(name.event())?);
        self.write_snapshot(origin, |snapshot_writer| {
            event::edit_occurrence(snapshot_writer, zone, name, choice, edit)
        })
    }

    /// Deletes an Event from a writable Calendar. For a Recurring Event or
    /// an Exception of the [`EventKind`] Exception, that is the whole
    /// Recurring Event with all its Exceptions; an Event of the kind single,
    /// a single-kind Exception too, goes alone.
    pub fn delete_event(&self, id: EventEntryId) -> Result<()> {
        self.write_snapshot(user_action(UserAction::Deleted), |snapshot_writer| {
            Opened::load(snapshot_writer, id)?.delete(snapshot_writer)
        })
    }

    /// Deletes one Occurrence of a Recurring Event, given by the
    /// [`OccurrenceName`] its [`Occurrence`] has, and leaves the rest of the
    /// Recurring Event in place: the Occurrence becomes a cancelled
    /// Exception, and an Exception that changed it is deleted. The only
    /// Occurrence of an Exception whose Recurring Event is gone is the
    /// Exception, which goes. `OccurrenceNotFound` for a name with no
    /// Occurrence of a Recurring Event to cancel: a single Event's, a
    /// Recurring Event's as a whole, or a recurrence ID the rule no longer
    /// gives, as after its start changed.
    pub fn delete_occurrence(&self, name: &OccurrenceName) -> Result<()> {
        self.write_snapshot(user_action(UserAction::Deleted), |snapshot_writer| {
            event::cancel_occurrence(snapshot_writer, name)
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
        self.write_snapshot(SnapshotOrigin::Import, |snapshot_writer| {
            import::run(snapshot_writer, preview, existing)
        })
    }

    /// Takes back the Snapshot `snapshot` with an Undo, a Snapshot of its
    /// own (ADR 0020, "An Undo"), limited to the Events of the UID `uid`
    /// where given, a move with both its sides ("Limited to one Event"):
    /// each Event it changed goes back to the version before, combined by
    /// Field Group with a later change. Any Snapshot in effect can be taken
    /// back, an Incoming Sync Snapshot too. Where it would leave out an Event
    /// (a Conflict, a Calendar marked read-only or removed), it writes nothing
    /// and asks first, unless `answer` answers. Refused, writing nothing, where
    /// it would change nothing, where it is taken back already and where it
    /// didn't change `uid`. The window calls it from ticket 183.
    pub fn undo_snapshot(
        &self,
        snapshot: SnapshotId,
        uid: Option<&str>,
        answer: Option<UndoAnswer>,
    ) -> Result<UndoReply> {
        self.write_snapshot(SnapshotOrigin::Undo, |snapshot_writer| {
            history::undo_snapshot(snapshot_writer, snapshot, uid, answer)
        })
    }

    /// Ctrl+Z (ADR 0020, "Ctrl+Z"): takes back the newest of the user's
    /// own Snapshots in effect, across all Calendars, as
    /// [`Core::undo_snapshot`] does, passing over those of which nothing
    /// can be written or whose Undo would change nothing; none when there
    /// is none.
    pub fn ctrl_z(&self) -> Result<Option<UndoReply>> {
        self.write_snapshot(SnapshotOrigin::Undo, history::ctrl_z)
    }

    /// Redo (ADR 0020, "Redo"): takes back the newest Undo in effect that
    /// isn't a redo, as [`Core::undo_snapshot`] does; none when there is
    /// none, as after a change of the user's own since.
    pub fn redo(&self) -> Result<Option<UndoReply>> {
        self.write_snapshot(SnapshotOrigin::Undo, history::redo)
    }

    /// Runs `change` as one Snapshot of `origin` and sends "Occurrences
    /// changed" for the Calendars it changed Events in.
    fn write_snapshot<T>(
        &self,
        origin: SnapshotOrigin,
        change: impl FnOnce(&mut SnapshotWriter) -> Result<T>,
    ) -> Result<T> {
        let written =
            history::write_snapshot(&self.store(), origin, self.clock.now().timestamp(), change)?;
        Ok(self.signal(written, origin))
    }

    /// Sends "Occurrences changed" for the Calendars of a Snapshot just
    /// made, once the Store lock is released. A change of `origin`
    /// other than a sync can add Unsent Changes, so it also sends "Sync
    /// status changed" for those of its Calendars that are a server
    /// Account's, and their Accounts; a sync sends its own as it ends.
    fn signal<T>(&self, written: history::Written<T>, origin: SnapshotOrigin) -> T {
        if !written.calendars.is_empty() {
            if !matches!(
                origin,
                SnapshotOrigin::FirstSync | SnapshotOrigin::IncomingSync
            ) {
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
    /// sends the change right after it. A sync of a Calendar runs both
    /// ways, so its Incoming Sync also brings in at once what the change's
    /// send leaves to it, such as a UID handed on after a delete. Nothing
    /// is asked for a Calendar whose Account is Offline: a Poll, or the
    /// network's return, sends its changes (ticket 18).
    fn after_local_change(&self, calendars: &[CalendarId]) {
        let to_send = self.sync_status().after_local_change(calendars);
        if !to_send.is_empty() {
            self.ask_for_sync(|scheduler| {
                for (account, calendar) in &to_send {
                    scheduler.ask_calendar(*account, *calendar);
                }
            });
        }
    }

    /// The Local Store, locked. Signals are sent only after the lock is
    /// released, so a subscriber can read straight away.
    fn store(&self) -> std::sync::MutexGuard<'_, Store> {
        self.store.lock().unwrap()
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

/// Every Calendar a server offers, added or not; none without a server.
fn offered_by(remote: Option<&dyn Remote>) -> Result<Vec<AvailableCalendar>> {
    remote.map_or_else(|| Ok(Vec::new()), Remote::discover)
}

/// The Snapshot's origin of a user action of the kind `action`.
fn user_action(action: UserAction) -> SnapshotOrigin {
    SnapshotOrigin::UserAction { action }
}

/// The core's edits answer the ID of the Event the changed Occurrence
/// belongs to afterwards, and IDs and Occurrence Names that name nothing any
/// more are not found; tested here, where the Local Store's rows are at hand.
#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use chrono::{DateTime, FixedOffset, NaiveDate};
    use chrono_tz::Tz;

    use crate::keyring::{Keyring, KeyringError};
    use crate::{
        Calendar, Clock, Colour, Core, CoreError, EventDraft, EventEntryId, Frequency, Occurrence,
        Repeat, RepeatEnd, Scope, ScopeChoice, ShownTimes, Signal, SignalSink,
    };

    struct FixedClock;

    impl Clock for FixedClock {
        fn now(&self) -> DateTime<FixedOffset> {
            DateTime::parse_from_rfc3339("2026-10-03T12:00:00+02:00").unwrap()
        }

        fn time_zone(&self) -> Tz {
            chrono_tz::Europe::Berlin
        }
    }

    struct NoSignals;

    impl SignalSink for NoSignals {
        fn send(&self, _signal: Signal) {}
    }

    /// No keyring: these tests use only the Local Account.
    struct NoKeyring;

    impl Keyring for NoKeyring {
        fn store(&self, _key: &str, _label: &str, _secret: &str) -> Result<(), KeyringError> {
            Err(KeyringError("no keyring in this test".into()))
        }

        fn secret(&self, _key: &str) -> Result<Option<String>, KeyringError> {
            Err(KeyringError("no keyring in this test".into()))
        }

        fn delete(&self, _key: &str) -> Result<(), KeyringError> {
            Err(KeyringError("no keyring in this test".into()))
        }
    }

    fn open(directory: &tempfile::TempDir) -> Core {
        Core::open(
            directory.path(),
            Arc::new(FixedClock),
            Arc::new(NoSignals),
            Arc::new(NoKeyring),
        )
        .unwrap()
    }

    fn calendar(core: &Core, name: &str) -> Calendar {
        let local = core.list_accounts().unwrap()[0].id;
        core.create_calendar(local, name, Colour::parse("#3366cc").unwrap())
            .unwrap()
    }

    fn timed(start: &str, end: &str) -> ShownTimes {
        ShownTimes::Timed {
            start: start.parse().unwrap(),
            end: end.parse().unwrap(),
        }
    }

    fn draft(calendar: &Calendar, title: &str, shown_times: ShownTimes) -> EventDraft {
        EventDraft {
            calendar_id: calendar.id,
            title: title.to_owned(),
            shown_times,
            location: String::new(),
            description: String::new(),
            repeat: None,
        }
    }

    /// The one Occurrence on `date`.
    fn on(core: &Core, date: &str) -> Occurrence {
        let day: NaiveDate = date.parse().unwrap();
        let mut found = core.occurrences(day, day.succ_opt().unwrap()).unwrap();
        assert_eq!(found.len(), 1, "one Occurrence on {date}");
        found.remove(0)
    }

    /// Yoga on Mondays from 5 October 2026, three times, with the draft
    /// that retitles one of its Occurrences.
    fn yoga(core: &Core, home: &Calendar) -> (EventEntryId, EventDraft) {
        let repeat = Some(Repeat {
            frequency: Frequency::Weekly,
            interval: 1,
            end: RepeatEnd::Count { count: 3 },
        });
        let times = timed("2026-10-05T18:00:00", "2026-10-05T19:00:00");
        let created = core
            .create_event(EventDraft {
                repeat,
                ..draft(home, "Yoga", times)
            })
            .unwrap();
        let second = timed("2026-10-12T18:00:00", "2026-10-12T19:00:00");
        let retitled = EventDraft {
            repeat,
            ..draft(home, "Yoga outside", second)
        };
        (created.id, retitled)
    }

    fn scope(scope: Scope) -> ScopeChoice {
        ScopeChoice {
            scope,
            exceptions_too: false,
            remove_dropped: true,
        }
    }

    /// Box 2: a move to another Calendar goes on in another Event Entry
    /// (ADR 0023, "Consequences"), which the edit answers; its Undo brings
    /// back the Event in its old one. An edit that stays answers the Event's
    /// own.
    #[test]
    fn a_move_answers_the_new_events_id_and_its_undo_the_old_ones() {
        let directory = tempfile::tempdir().unwrap();
        let core = open(&directory);
        let [home, work] = ["Home", "Work"].map(|name| calendar(&core, name));
        let times = timed("2026-10-05T09:00:00", "2026-10-05T10:00:00");
        let old = (core.create_event(draft(&home, "Dentist", times)).unwrap()).id;

        let edited = core.edit_event(old, draft(&home, "Doctor", times));
        assert_eq!(edited.unwrap(), old);
        let moved = core.edit_event(old, draft(&work, "Doctor", times));

        let moved = moved.unwrap();
        assert_ne!(moved, old);
        assert_eq!(on(&core, "2026-10-05").event, moved);
        assert!(matches!(core.event(old), Err(CoreError::EventNotFound)));
        core.ctrl_z().unwrap().expect("the move taken back");
        assert_eq!(on(&core, "2026-10-05").event, old);
        assert_eq!(core.event(old).unwrap().title, "Doctor");
    }

    /// Box 3: "this event only" answers the Exception the Occurrence became.
    #[test]
    fn this_event_only_answers_the_new_exceptions_id() {
        let directory = tempfile::tempdir().unwrap();
        let core = open(&directory);
        let home = calendar(&core, "Home");
        let (series, retitled) = yoga(&core, &home);
        let second = on(&core, "2026-10-12").name;

        let answered = core.edit_occurrence(&second, scope(Scope::This), retitled);

        let exception = on(&core, "2026-10-12").event;
        assert_ne!(exception, series);
        assert_eq!(answered.unwrap(), exception);
    }

    /// Box 3: "all events" answers the Recurring Event, whose Occurrence
    /// it stays.
    #[test]
    fn all_events_answers_the_recurring_events_id() {
        let directory = tempfile::tempdir().unwrap();
        let core = open(&directory);
        let home = calendar(&core, "Home");
        let (series, retitled) = yoga(&core, &home);
        let second = on(&core, "2026-10-12").name;

        let answered = core.edit_occurrence(&second, scope(Scope::All), retitled);

        assert_eq!(on(&core, "2026-10-12").event, series);
        assert_eq!(answered.unwrap(), series);
    }

    /// Changes the Occurrence on 12 October 2026 to `change`, in `scope`,
    /// and asserts that the edit answered the Event Entry of the Event that
    /// Occurrence belongs to afterwards.
    fn answers_the_occurrences_event(core: &Core, scope: ScopeChoice, change: EventDraft) {
        let occurrence = on(core, "2026-10-12");
        let answered = core
            .edit_occurrence(&occurrence.name, scope, change)
            .unwrap();
        assert_eq!(answered, on(core, "2026-10-12").event);
    }

    /// From the review: "this event only" on an Exception answers the
    /// Exception, which stays in its Event Entry.
    #[test]
    fn this_event_only_on_an_exception_answers_the_exception() {
        let directory = tempfile::tempdir().unwrap();
        let core = open(&directory);
        let home = calendar(&core, "Home");
        let (_, retitled) = yoga(&core, &home);
        answers_the_occurrences_event(&core, scope(Scope::This), retitled.clone());
        let exception = on(&core, "2026-10-12").event;

        let again = EventDraft {
            title: "Yoga in the park".to_owned(),
            ..retitled
        };
        answers_the_occurrences_event(&core, scope(Scope::This), again);

        assert_eq!(on(&core, "2026-10-12").event, exception);
    }

    /// From the review: "this event only" into another Calendar answers the
    /// Event the Occurrence became there.
    #[test]
    fn this_event_only_into_another_calendar_answers_the_new_event() {
        let directory = tempfile::tempdir().unwrap();
        let core = open(&directory);
        let [home, work] = ["Home", "Work"].map(|name| calendar(&core, name));
        let (_, retitled) = yoga(&core, &home);

        let moved = EventDraft {
            calendar_id: work.id,
            ..retitled
        };
        answers_the_occurrences_event(&core, scope(Scope::This), moved);

        assert_eq!(on(&core, "2026-10-12").calendar_id, work.id);
    }

    /// From the review: "all events" from an Exception answers the Event its
    /// Occurrence belongs to afterwards, and "all events" into another
    /// Calendar the Recurring Event there.
    #[test]
    fn all_events_answers_the_occurrences_event_afterwards() {
        let directory = tempfile::tempdir().unwrap();
        let core = open(&directory);
        let [home, work] = ["Home", "Work"].map(|name| calendar(&core, name));
        let (_, retitled) = yoga(&core, &home);
        answers_the_occurrences_event(&core, scope(Scope::This), retitled.clone());

        let renamed = EventDraft {
            title: "Yoga in the park".to_owned(),
            ..retitled.clone()
        };
        answers_the_occurrences_event(&core, scope(Scope::All), renamed);
        let moved = EventDraft {
            calendar_id: work.id,
            ..retitled
        };
        answers_the_occurrences_event(&core, scope(Scope::All), moved);

        assert_eq!(on(&core, "2026-10-12").calendar_id, work.id);
    }

    /// Box 4: the ID of a deleted Event names no current Event, so every
    /// operation gives the not-found error; its History is still read by it.
    /// (A single Event made again with its UID is the same Event Entry, so
    /// its ID names it again: `core/tests/events.rs`.)
    #[test]
    fn the_id_of_a_deleted_event_is_not_found() {
        let directory = tempfile::tempdir().unwrap();
        let core = open(&directory);
        let home = calendar(&core, "Home");
        let times = timed("2026-10-05T09:00:00", "2026-10-05T10:00:00");
        let gone = (core.create_event(draft(&home, "Dentist", times)).unwrap()).id;
        core.delete_event(gone).unwrap();
        core.create_event(draft(&home, "Doctor", times)).unwrap();

        let not_found =
            |result: Result<(), CoreError>| matches!(result, Err(CoreError::EventNotFound));
        assert!(not_found(core.event(gone).map(drop)));
        assert!(not_found(core.original_server_data(gone).map(drop)));
        assert!(not_found(
            core.edit_event(gone, draft(&home, "Dentist", times))
                .map(drop)
        ));
        assert!(not_found(core.reschedule_event(gone, times).map(drop)));
        assert!(not_found(core.delete_event(gone)));
        assert!(!core.event_history(gone).unwrap().is_empty());
        assert_eq!(on(&core, "2026-10-05").title, "Doctor");
    }

    /// From the review, box 4: an Exception the user makes again for an
    /// Occurrence whose Exception was removed is a new Event Entry (ADR
    /// 0023), of the same Calendar, UID and recurrence ID; the removed
    /// Exception's ID never names it.
    #[test]
    fn the_id_of_a_removed_exception_never_names_the_one_made_again() {
        let directory = tempfile::tempdir().unwrap();
        let core = open(&directory);
        let home = calendar(&core, "Home");
        let (_, retitled) = yoga(&core, &home);
        let this = scope(Scope::This);
        let removed =
            (core.edit_occurrence(&on(&core, "2026-10-12").name, this, retitled.clone())).unwrap();
        let first = on(&core, "2026-10-05").name;
        let later = timed("2026-10-05T19:00:00", "2026-10-05T20:00:00");
        core.reschedule_occurrence(&first, scope(Scope::All), later)
            .unwrap();
        assert_eq!(
            on(&core, "2026-10-12").title,
            "Yoga",
            "the Exception was removed"
        );
        let back = timed("2026-10-05T18:00:00", "2026-10-05T19:00:00");
        let first = on(&core, "2026-10-05").name;
        core.reschedule_occurrence(&first, scope(Scope::All), back)
            .unwrap();
        let made_again =
            (core.edit_occurrence(&on(&core, "2026-10-12").name, this, retitled)).unwrap();

        assert_ne!(made_again, removed);
        assert_eq!(core.event(made_again).unwrap().title, "Yoga outside");
        assert!(matches!(core.event(removed), Err(CoreError::EventNotFound)));
    }

    /// Box 8: an Occurrence Name whose recurrence ID the Recurring Event's
    /// rule no longer gives, as after its start changed, names an
    /// Occurrence that is gone.
    #[test]
    fn a_name_whose_occurrence_the_rule_no_longer_gives_is_gone() {
        let directory = tempfile::tempdir().unwrap();
        let core = open(&directory);
        let home = calendar(&core, "Home");
        let (series, retitled) = yoga(&core, &home);
        let second = on(&core, "2026-10-12").name;
        let later = timed("2026-10-05T19:00:00", "2026-10-05T20:00:00");
        core.reschedule_event(series, later).unwrap();

        let gone =
            |result: Result<(), CoreError>| matches!(result, Err(CoreError::OccurrenceNotFound));
        assert!(gone(
            core.exception_counts(&second, retitled.clone()).map(drop)
        ));
        assert!(gone(
            core.edit_occurrence(&second, scope(Scope::This), retitled)
                .map(drop)
        ));
        assert!(gone(core.delete_occurrence(&second)));
        assert_ne!(on(&core, "2026-10-12").name, second);
    }
}
